use super::*;

#[test]
fn only_paper_specific_https_png_hosts_are_allowed() {
    let map = "https://idictation-article.oss-cn-beijing.aliyuncs.com/map.png";
    let chart = "https://xxf-audio.oss-cn-beijing.aliyuncs.com/chart.png";
    assert!(target(Kind::Map, map).is_ok());
    assert!(target(Kind::Chart, chart).is_ok());
    assert!(target(Kind::Map, chart).is_err());
    assert!(target(Kind::Chart, map).is_err());
    for bad in [
        map.replace("https:", "http:"),
        map.replace(".com/", ".com:444/"),
        map.replace(".com/", ".com.example.org/"),
        map.replace(".com/", ".com@example.org/"),
        map.replace("https://", "https://user@"),
        format!("{map}#fragment"),
        map.replace(".png", ".svg"),
    ] {
        assert!(target(Kind::Map, &bad).is_err());
    }
}

#[test]
fn png_is_decoded_before_embedding_and_bad_images_fail_closed() {
    let mut bytes = Vec::new();
    let encoder = png::Encoder::new(&mut bytes, 1, 1);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0]).unwrap();
    writer.finish().unwrap();
    let data = png_data(&bytes).unwrap();
    validate_map(&data).unwrap();
    assert!(validate_map(&format!("{data}\" onerror=\"alert(1)")).is_err());
    assert!(validate_map("https://example.org/foo.png").is_err());
    assert!(png_data(&bytes[..8]).is_err());
    assert!(png_data(b"<svg/>").is_err());
    bytes.resize(LIMIT + 1, 0);
    assert!(png_data(&bytes).is_err());
}
