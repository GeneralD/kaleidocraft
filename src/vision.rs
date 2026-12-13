//! Finds faces and people in camera pictures with macOS's Vision framework, on a thread of its
//! own so the preview never waits for it.

use crate::mailbox::{Mailbox, locked};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// x, y in 0..1 with (0, 0) at the top left of the picture.
pub type Point = [f32; 2];

/// Outlines of one face.
#[derive(Default, Clone)]
pub struct Face {
    /// The jaw, from one ear over the chin to the other.
    pub contour: Vec<Point>,
    pub left_eye: Vec<Point>,
    pub right_eye: Vec<Point>,
    pub left_brow: Vec<Point>,
    pub right_brow: Vec<Point>,
    pub outer_lips: Vec<Point>,
    pub inner_lips: Vec<Point>,
}

/// How much each spot belongs to a person, top row first.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct Analysis {
    pub faces: Vec<Face>,
    pub person: Option<Mask>,
}

#[derive(Clone, Copy)]
pub struct Needs {
    pub faces: bool,
    pub person: bool,
}

/// Packed RGB, top row first.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

type Found = Result<Arc<Analysis>, String>;

pub struct Analyzer {
    mail: Arc<Mailbox<(Picture, Needs)>>,
    found: Arc<Mutex<Option<Found>>>,
    thread: Option<JoinHandle<()>>,
}

impl Analyzer {
    pub fn start() -> Self {
        let mail: Arc<Mailbox<(Picture, Needs)>> = Arc::default();
        let found: Arc<Mutex<Option<Found>>> = Arc::default();
        let (inbox, out) = (mail.clone(), found.clone());
        let thread = std::thread::spawn(move || run(&inbox, &out));
        Analyzer { mail, found, thread: Some(thread) }
    }

    pub fn push(&self, picture: Picture, needs: Needs) {
        self.mail.put((picture, needs));
    }

    /// The newest answer, if there has been one.
    pub fn latest(&self) -> Option<Found> {
        locked(&self.found).clone()
    }
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        self.mail.close();
        if self.thread.take().is_some_and(|t| t.join().is_err()) {
            eprintln!("vision: the analysing thread stopped unexpectedly");
        }
    }
}

fn run(mail: &Mailbox<(Picture, Needs)>, out: &Mutex<Option<Found>>) {
    #[cfg(target_os = "macos")]
    {
        let mut detector = mac::Detector::new();
        while let Some((picture, needs)) = mail.take() {
            let result = detector.analyze(&picture, needs).map(Arc::new);
            *locked(out) = Some(result);
        }
    }
    #[cfg(not(target_os = "macos"))]
    while mail.take().is_some() {
        *locked(out) = Some(Err("Face and person detection is only available on macOS.".into()));
    }
}

#[cfg(target_os = "macos")]
pub mod mac {
    use super::{Analysis, Face, Mask, Needs, Picture};
    use objc2::AnyThread;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyObject;
    use objc2_core_foundation::{CFRetained, CGSize};
    use objc2_core_video::{
        CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
        CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
        kCVPixelFormatType_32BGRA, kCVPixelFormatType_OneComponent8,
    };
    use objc2_foundation::{NSArray, NSDictionary};
    use objc2_vision::{
        VNDetectFaceLandmarksRequest, VNFaceLandmarkRegion2D, VNGeneratePersonSegmentationRequest,
        VNGeneratePersonSegmentationRequestQualityLevel, VNImageOption, VNImageRequestHandler, VNRequest,
    };
    use std::ptr::{NonNull, null_mut};

    /// The requests are kept between pictures, which lets Vision steady the person mask over time.
    pub struct Detector {
        faces: Retained<VNDetectFaceLandmarksRequest>,
        person: Retained<VNGeneratePersonSegmentationRequest>,
    }

    impl Detector {
        pub fn new() -> Detector {
            // SAFETY: plain constructors and setters with documented constant values.
            unsafe {
                let person = VNGeneratePersonSegmentationRequest::new();
                person.setQualityLevel(VNGeneratePersonSegmentationRequestQualityLevel::Balanced);
                person.setOutputPixelFormat(kCVPixelFormatType_OneComponent8);
                Detector { faces: VNDetectFaceLandmarksRequest::new(), person }
            }
        }

        pub fn analyze(&mut self, picture: &Picture, needs: Needs) -> Result<Analysis, String> {
            autoreleasepool(|_| {
                let buffer = pixel_buffer(picture)?;
                let options: Retained<NSDictionary<VNImageOption, AnyObject>> = NSDictionary::new();
                // SAFETY: the buffer is a complete BGRA picture and the options are empty.
                let handler = unsafe { VNImageRequestHandler::initWithCVPixelBuffer_options(VNImageRequestHandler::alloc(), &buffer, &options) };
                let mut requests: Vec<&VNRequest> = vec![];
                if needs.faces {
                    requests.push(&self.faces);
                }
                if needs.person {
                    requests.push(&self.person);
                }
                handler.performRequests_error(&NSArray::from_slice(&requests)).map_err(|e| format!("Vision: {}", e.localizedDescription()))?;
                Ok(Analysis {
                    faces: if needs.faces { self.found_faces() } else { vec![] },
                    person: if needs.person { self.found_mask() } else { None },
                })
            })
        }

        fn found_faces(&self) -> Vec<Face> {
            // SAFETY: reading the results of a request that was just performed.
            let Some(results) = (unsafe { self.faces.results() }) else { return vec![] };
            results
                .iter()
                .filter_map(|observation| {
                    // SAFETY: plain property reads.
                    let marks = unsafe { observation.landmarks() }?;
                    // SAFETY: as above.
                    unsafe {
                        Some(Face {
                            contour: points(marks.faceContour()),
                            left_eye: points(marks.leftEye()),
                            right_eye: points(marks.rightEye()),
                            left_brow: points(marks.leftEyebrow()),
                            right_brow: points(marks.rightEyebrow()),
                            outer_lips: points(marks.outerLips()),
                            inner_lips: points(marks.innerLips()),
                        })
                    }
                })
                .collect()
        }

        fn found_mask(&self) -> Option<Mask> {
            // SAFETY: reading the result of a request that was just performed; the mask buffer
            // is locked while its memory is read and each row is `width` bytes of `stride`.
            unsafe {
                let observation = self.person.results()?.iter().next()?;
                let buffer = observation.pixelBuffer();
                let (width, height) = (CVPixelBufferGetWidth(&buffer), CVPixelBufferGetHeight(&buffer));
                if CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly) != 0 {
                    return None;
                }
                let (base, stride) = (CVPixelBufferGetBaseAddress(&buffer).cast::<u8>(), CVPixelBufferGetBytesPerRow(&buffer));
                let data = (!base.is_null()).then(|| (0..height).flat_map(|y| std::slice::from_raw_parts(base.add(y * stride), width).iter().copied()).collect());
                CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly);
                data.map(|data| Mask { width, height, data })
            }
        }
    }

    /// Vision counts from the bottom left; we count from the top left.
    fn points(region: Option<Retained<VNFaceLandmarkRegion2D>>) -> Vec<[f32; 2]> {
        let Some(region) = region else { return vec![] };
        // SAFETY: Vision returns `pointCount` points that live as long as the region.
        unsafe {
            let count = region.pointCount();
            let first = region.pointsInImageOfSize(CGSize { width: 1.0, height: 1.0 });
            std::slice::from_raw_parts(first.as_ptr(), count).iter().map(|p| [p.x as f32, 1.0 - p.y as f32]).collect()
        }
    }

    fn pixel_buffer(picture: &Picture) -> Result<CFRetained<CVPixelBuffer>, String> {
        let (w, h) = (picture.width, picture.height);
        if w == 0 || h == 0 || picture.rgb.len() < w * h * 3 {
            return Err("empty picture".into());
        }
        let mut raw: *mut CVPixelBuffer = null_mut();
        // SAFETY: `raw` is a valid out pointer.
        let status = unsafe { CVPixelBufferCreate(None, w, h, kCVPixelFormatType_32BGRA, None, NonNull::from(&mut raw)) };
        let made = NonNull::new(raw).filter(|_| status == 0).ok_or("macOS could not create a picture buffer")?;
        // SAFETY: a successful create hands us one reference.
        let buffer = unsafe { CFRetained::from_raw(made) };
        // SAFETY: the buffer is locked while written; every row has at least `w * 4` bytes.
        unsafe {
            if CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags(0)) != 0 {
                return Err("macOS could not open the picture buffer".into());
            }
            let (base, stride) = (CVPixelBufferGetBaseAddress(&buffer).cast::<u8>(), CVPixelBufferGetBytesPerRow(&buffer));
            if !base.is_null() {
                for (y, line) in picture.rgb.chunks_exact(w * 3).take(h).enumerate() {
                    let row = std::slice::from_raw_parts_mut(base.add(y * stride), w * 4);
                    for (out, rgb) in row.chunks_exact_mut(4).zip(line.chunks_exact(3)) {
                        out.copy_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
                    }
                }
            }
            CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags(0));
        }
        Ok(buffer)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Both requests run on a picture with nobody in it.
        #[test]
        fn an_empty_scene_has_no_face_and_hardly_any_person() -> Result<(), String> {
            let picture = Picture { width: 320, height: 180, rgb: [90, 120, 160].repeat(320 * 180) };
            let found = Detector::new().analyze(&picture, Needs { faces: true, person: true })?;
            assert!(found.faces.is_empty());
            let mask = found.person.ok_or("no mask came back")?;
            assert_eq!(mask.data.len(), mask.width * mask.height);
            let person = mask.data.iter().filter(|v| **v > 127).count();
            assert!(person < mask.data.len() / 10, "{person} of {}", mask.data.len());
            Ok(())
        }
    }
}
