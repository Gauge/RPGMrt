fn capture_recovery_requests() -> String {
    use std::fmt::Write;

    let cfg = crate::config::defaults();
    let mut snapshots = String::new();
    let repeated = "a".repeat(1100);
    let repeated: &'static str = Box::leak(repeated.into_boxed_str());
    let cases = [
        ("detect_language", vec!["Japanese"]),
        ("single_plain", vec!["No marker", "Still no marker", r"Hello ♥ \N[1]"]),
        ("numbered_batch_recovery", vec!["No array", "0\t\"First\"\n1\t\"Second\""]),
        ("batch_loop_retry", vec![repeated, r#"["First","Second"]"#]),
        ("batch_wrapper_retry", vec!["before: Earlier line", r#"["First"]"#]),
        ("endpoint_json_object", vec![r#"{"translations":["First"]}"#, r#"{"pronouns":"they","confidence":1}"#]),
        ("cjk_to_latin", vec![r#"["Bonjour"]"#]),
        ("latin_to_cjk", vec![r#"["こんにちは"]"#]),
        ("script_names", vec![r#"["Hello"]"#]),
    ];
    for (kind, replies) in cases {
        let request_count = replies.len();
        let (base, seen) =
            capture_server(replies, |raw| String::from_utf8(raw.to_vec()).unwrap());
        let model = "fixture";
        let llm = if kind == "batch_loop_retry" {
            Llm::with_prompt_profile(
                &cfg, &base, model, crate::runtime::prompt_profile("index-translate-2b").unwrap(),
                &mut |_| {},
            ).unwrap()
        } else {
            Llm::from_backend(&cfg, Profile {
                base,
                model: model.into(),
                json_mode: (kind == "endpoint_json_object").then(|| "json_object".into()),
                ..Profile::default()
            }, None, Box::new(if kind == "single_plain" {
                EndpointBackend::external_fixture()
            } else {
                EndpointBackend::default()
            })).unwrap()
        };
        let batch = |rows: &[&str], src, tgt| llm.translate_batch(
            &rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>(),
            src, tgt, None, &[], &[], 0,
        ).unwrap();
        match kind {
            "detect_language" => assert_eq!(llm.detect_language(&["前の行".into()]).unwrap(), "Japanese"),
            "single_plain" => assert_eq!(
                llm.translate_single(r"こんにちは ♥ \N[1]", "Japanese", "English", Some("before: 前の行")).as_deref(),
                Some(r"Hello ♥ \N[1]")
            ),
            "numbered_batch_recovery" | "batch_loop_retry" => assert_eq!(
                batch(&["最初","次"], "Japanese", "English"), ["First", "Second"]
            ),
            "batch_wrapper_retry" => assert_eq!(batch(&["最初"], "Japanese", "English"), ["First"]),
            "endpoint_json_object" => {
                assert_eq!(batch(&["最初"], "Japanese", "English"), ["First"]);
                capture_character_request(&llm);
            }
            "cjk_to_latin" => assert_eq!(batch(&["안녕하세요"], "Korean", "French"), ["Bonjour"]),
            "latin_to_cjk" => assert_eq!(batch(&["Hello"], "English", "Japanese"), ["こんにちは"]),
            "script_names" => assert_eq!(batch(&["Привет"], "Russian", "English"), ["Hello"]),
            _ => unreachable!(),
        }
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), request_count, "{kind}");
        for (index, body) in seen.iter().enumerate() {
            writeln!(snapshots, "{kind} {} {body}", index + 1).unwrap();
        }
    }
    snapshots
}
