use bandori_std::roster::PersonaDef;

/// Roster character row for this skill's owner (ABI v63).
pub const CHARACTER: PersonaDef = PersonaDef::new(r#"弦卷心"#)
    .display(r#"弦卷心"#)
    .latin(r#"Tsurumaki Kokoro"#)
    .group(r#"Hello, Happy World!"#)
    .color(r#"#FFEE22"#)
    .skill(r#"弦卷集团"#)
    .text(
        r#"[自动]：
（1）游戏开始时：自己[获得]1000资金。
（2）自己[经过]CiRCLE时：自己[获得]1500资金。"#,
    )
    .cn_id(r#"011"#)
    .art("")
    .costume("")
    .exclusive_cards(&[r#"前往笑容集结的地方！"#])
    .preset(&[])
    .variant_of("")
    .variant_tag("");
