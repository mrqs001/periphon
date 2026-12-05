use periphon::linux::{client, playback};
use serde_json::Value;
#[test]
#[ignore = "run tests/playback-session to provide an isolated PipeWire graph"]
fn repair_stream_on_private_audio_server() {
    assert_eq!(
        std::env::var("PERIPHON_TEST_AUDIO").as_deref(),
        Ok("private")
    );
    let address = "00:00:00:00:00:01";
    let sink = "bluez_output.00_00_00_00_00_01.1";
    let graph: Vec<Value> = serde_json::from_slice(&client("pw-dump", &[]).unwrap()).unwrap();
    let node = graph
        .iter()
        .find(|n| {
            n["info"]["props"]["media.class"] == "Stream/Output/Audio"
                && n["info"]["props"]["application.name"] == "Periphon test"
        })
        .unwrap();
    let id = node["id"].to_string();
    client(
        "pw-cli",
        &["set-param", &id, "Props", "{ volume: 0.00390625 }"],
    )
    .unwrap();
    client("pactl", &["set-sink-volume", sink, "80%", "40%"]).unwrap();
    let found = playback::scan(address).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0]["gain"].as_f64().unwrap() - 1.0 / 256.0).abs() < 0.00001);
    let serial = found[0]["serial"].as_u64().unwrap();
    assert!(playback::repair(address, serial + 100000).is_err());
    playback::repair(address, serial).unwrap();
    assert!(playback::scan(address).unwrap().is_empty());
    let sinks: Vec<Value> =
        serde_json::from_slice(&client("pactl", &["-f", "json", "list", "sinks"]).unwrap())
            .unwrap();
    let levels = &sinks.iter().find(|s| s["name"] == sink).unwrap()["volume"];
    assert_eq!(levels["front-left"]["value"], 13107);
    assert!(
        levels["front-right"]["value"]
            .as_u64()
            .unwrap()
            .abs_diff(6553)
            <= 1
    );
}
