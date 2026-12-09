//! Tests binding the pinned download sets (`pdfcer-ocr-pins`) to what
//! pdfcer-core's engines and bundled assets expect.

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use crate::addon_manifest::{parse_manifest, to_hex};
    use crate::models::*;

    #[test]
    fn every_pin_is_https_and_a_lowercase_sha256() {
        for set in FETCHABLE_MODELS {
            assert!(!set.files.is_empty(), "{}", set.engine);
            for f in set.files {
                assert!(f.url.starts_with("https://"), "{}", f.url);
                assert_eq!(f.sha256.len(), 64, "{}", f.file_name);
                assert!(
                    f.sha256
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
                    "{}",
                    f.sha256
                );
                assert!(!f.file_name.contains(['/', '\\']), "{}", f.file_name);
                if f.url.starts_with("https://huggingface.co/") && set.name != "ocrs" {
                    let rev = f.url.split("/resolve/").nth(1).expect("resolve URL");
                    assert_eq!(rev.find('/'), Some(40), "{} names a commit", f.url);
                }
            }
        }
    }

    #[test]
    fn names_are_unique_and_each_manifest_parses_back_to_its_set() {
        for (i, set) in FETCHABLE_MODELS.iter().enumerate() {
            assert!(
                FETCHABLE_MODELS.iter().take(i).all(|s| s.name != set.name),
                "{} twice",
                set.name
            );
            let m = parse_manifest(&set.manifest()).expect(set.name);
            assert_eq!((m.name.as_str(), m.engine.as_str()), (set.name, set.engine));
            assert_eq!(m.label.as_deref(), Some(set.label));
            assert_eq!(m.licence.as_deref(), Some(set.licence));
            assert!(m.unknown_keys.is_empty(), "{:?}", m.unknown_keys);
            let digests: Vec<_> = m
                .files
                .iter()
                .map(|d| (d.file.clone(), to_hex(&d.sha256)))
                .collect();
            let pins: Vec<_> = set
                .files
                .iter()
                .map(|f| (f.file_name.to_owned(), f.sha256.to_owned()))
                .collect();
            assert_eq!(digests, pins, "{}", set.name);
        }
    }

    #[cfg(feature = "ocrs")]
    #[test]
    fn the_ocrs_set_is_what_the_engine_loads() {
        use crate::engine_ocrs::{DETECTION_MODEL, MODEL_DIR, RECOGNITION_MODEL};
        let set = fetchable_models("ocrs").expect("ocrs is fetchable");
        assert_eq!(set.folder, MODEL_DIR);
        let names: Vec<_> = set.files.iter().map(|f| f.file_name).collect();
        assert_eq!(names, [DETECTION_MODEL, RECOGNITION_MODEL]);
    }

    #[cfg(feature = "paddle")]
    #[test]
    fn the_paddle_sets_are_what_the_engine_loads() {
        use crate::engine_paddle::{
            DETECTION_CONFIG, DETECTION_MODEL, INFERENCE_CONFIG, RECOGNITION_MODEL,
        };
        let names = |n| -> Vec<_> {
            let set = fetchable_model(n).expect(n);
            assert_eq!(set.engine, "paddle");
            set.files.iter().map(|f| f.file_name).collect()
        };
        assert_eq!(
            names("ppocrv5-latin"),
            [DETECTION_MODEL, RECOGNITION_MODEL, INFERENCE_CONFIG]
        );
        assert_eq!(names("ppocrv4-ch-en"), [DETECTION_MODEL, RECOGNITION_MODEL]);
        for v6 in ["ppocrv6-tiny", "ppocrv6-small", "ppocrv6-medium"] {
            assert_eq!(
                names(v6),
                [
                    DETECTION_MODEL,
                    DETECTION_CONFIG,
                    RECOGNITION_MODEL,
                    INFERENCE_CONFIG
                ]
            );
        }
    }

    #[test]
    fn the_bundled_paddle_set_matches_its_download() {
        let bundled =
            include_str!("../../../pdfcer-core/assets/models/paddle/pdfcer-ocr-model.txt");
        let bundled = parse_manifest(bundled).expect("bundled manifest");
        let fetched = parse_manifest(&fetchable_model(&bundled.name).expect("pinned").manifest())
            .expect("fetched manifest");
        assert_eq!(bundled.files, fetched.files);
    }

    #[test]
    fn the_ocrcer_pin_is_the_vendored_release_model() {
        let vendored = include_str!("../../../../vendor/ocrcer-core/VENDORED");
        let file = fetchable_model("ocrcer")
            .expect("pinned")
            .files
            .first()
            .expect("the ocrcer set names its model");
        let line = format!("model-sha256 = {}", file.sha256);
        assert!(vendored.lines().any(|l| l.trim() == line), "{line}");
    }

    #[test]
    fn an_unknown_engine_or_name_is_none() {
        assert!(fetchable_models("paddle-vl").is_none());
        assert!(fetchable_models("tesseract").is_none());
        assert!(fetchable_models("").is_none());
        assert!(fetchable_model("paddle").is_none());
        assert_eq!(
            fetchable_models("paddle").map(|s| s.name),
            Some("ppocrv5-latin")
        );
    }

    #[test]
    fn the_attribution_names_licence_creator_and_source() {
        let line = fetchable_models("ocrs").map(FetchableModels::attribution);
        assert_eq!(
            line.as_deref(),
            Some(
                "licence CC-BY-SA-4.0 <https://creativecommons.org/licenses/by-sa/4.0/>, \
                 creator Robert Knight, source the ocrs project. Redistributing these files \
                 carries that licence's attribution and share-alike terms"
            )
        );
    }
}
