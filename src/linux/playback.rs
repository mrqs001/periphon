//! Repair only the scalar gain of a selected playback stream on the selected sink.
use super::client;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io;

fn integer(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

pub fn streams(graph: &[Value], sink: &str) -> Vec<Value> {
    let sink_id = graph
        .iter()
        .find(|n| {
            n["info"]["props"]["node.name"] == sink
                && n["info"]["props"]["media.class"] == "Audio/Sink"
        })
        .and_then(|n| integer(&n["id"]));
    let Some(sink_id) = sink_id else {
        return vec![];
    };
    let targets: BTreeSet<_> = graph
        .iter()
        .filter(|n| {
            n["type"] == "PipeWire:Interface:Link"
                && integer(&n["info"]["input-node-id"]) == Some(sink_id)
        })
        .filter_map(|n| integer(&n["info"]["output-node-id"]))
        .collect();
    graph
        .iter()
        .filter_map(|n| {
            let props = &n["info"]["props"];
            let id = integer(&n["id"])?;
            if props["media.class"] != "Stream/Output/Audio" || !targets.contains(&id) {
                return None;
            }
            let params = n["info"]["params"]["Props"].as_array()?;
            let gain = params.iter().find_map(|p| p["volume"].as_f64())?;
            if !(0.0..1.0).contains(&gain) || gain == 0.0 {
                return None;
            }
            Some(
                json!({"name":props["application.name"].as_str().unwrap_or("Playback stream"),
            "id":id,"serial":integer(&props["object.serial"])?,"gain":gain}),
            )
        })
        .collect()
}
fn graph() -> io::Result<Vec<Value>> {
    Ok(serde_json::from_slice(&client("pw-dump", &[])?)?)
}
fn find_sink(addr: &str) -> io::Result<Value> {
    let sinks: Vec<Value> =
        serde_json::from_slice(&client("pactl", &["-f", "json", "list", "sinks"])?)?;
    let prefix = format!("bluez_output.{}.", addr.replace(':', "_"));
    sinks
        .into_iter()
        .find(|s| {
            s["name"].as_str().is_some_and(|n| n.starts_with(&prefix))
                || s["properties"]["api.bluez5.address"]
                    .as_str()
                    .is_some_and(|a| a.eq_ignore_ascii_case(addr))
        })
        .ok_or_else(|| io::Error::other("Headphone output is unavailable"))
}
pub fn scan(addr: &str) -> io::Result<Vec<Value>> {
    let s = find_sink(addr)?;
    Ok(streams(
        &graph()?,
        s["name"]
            .as_str()
            .ok_or_else(|| io::Error::other("Missing output name"))?,
    ))
}
pub fn repair(addr: &str, serial: u64) -> io::Result<()> {
    let validate = || {
        scan(addr)?
            .into_iter()
            .find(|v| v["serial"] == serial)
            .ok_or_else(|| io::Error::other("The stream changed or already has normal gain"))
    };
    validate()?;
    let s = find_sink(addr)?;
    let name = s["name"]
        .as_str()
        .ok_or_else(|| io::Error::other("Missing output name"))?;
    let levels = s["volume"]
        .as_object()
        .ok_or_else(|| io::Error::other("Missing output volume"))?;
    let max = levels
        .values()
        .filter_map(|c| c["value"].as_u64())
        .max()
        .ok_or_else(|| io::Error::other("Unknown output volume"))?;
    if max > 13107 {
        // Use the advertised channel order and preserve the balance.
        let channels = s["channel_map"]
            .as_str()
            .ok_or_else(|| io::Error::other("Missing channel map"))?;
        let mut args = vec!["set-sink-volume".to_string(), name.into()];
        for ch in channels.split(',') {
            let v = levels[ch.trim()]["value"]
                .as_u64()
                .ok_or_else(|| io::Error::other("Unknown channel volume"))?;
            args.push((v * 13107 / max).to_string());
        }
        client(
            "pactl",
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
    }
    let fresh = find_sink(addr)?;
    if fresh["name"] != name
        || !fresh["volume"].as_object().is_some_and(|c| {
            !c.is_empty()
                && c.values()
                    .all(|v| v["value"].as_u64().is_some_and(|x| x <= 13107))
        })
    {
        return Err(io::Error::other(
            "Could not confirm the headphone output is at or below 20%",
        ));
    }
    let selected = validate()?;
    client(
        "pw-cli",
        &[
            "set-param",
            &selected["id"].to_string(),
            "Props",
            "{ volume: 1.0 }",
        ],
    )?;
    if !graph()?.iter().any(|n| {
        integer(&n["info"]["props"]["object.serial"]) == Some(serial)
            && n["info"]["params"]["Props"]
                .as_array()
                .is_some_and(|ps| ps.iter().any(|p| p["volume"].as_f64() == Some(1.0)))
    }) {
        return Err(io::Error::other("The stream did not confirm normal gain"));
    }
    Ok(())
}
pub fn snapshot(addr: &str) -> io::Result<Value> {
    let s = find_sink(addr)?;
    let channels = s["volume"]
        .as_object()
        .ok_or_else(|| io::Error::other("Missing channel levels"))?;
    let levels = channels
        .values()
        .filter_map(|v| v["value"].as_f64())
        .collect::<Vec<_>>();
    let volume = if levels.is_empty() {
        None
    } else {
        Some((levels.iter().sum::<f64>() * 100.0 / 65536.0 / levels.len() as f64).round() as i32)
    };
    Ok(
        json!({"available":true,"volume":volume,"muted":s["mute"],"codec":s["properties"]["api.bluez5.codec"],"profile":s["properties"]["api.bluez5.profile"]}),
    )
}
pub fn set(addr: &str, key: &str, v: &Value) -> io::Result<()> {
    let s = find_sink(addr)?;
    let name = s["name"]
        .as_str()
        .ok_or_else(|| io::Error::other("Missing output name"))?;
    let (action, value, field) = match key {
        "setMute" if v.is_boolean() => ("set-sink-mute", u8::from(v == true).to_string(), "muted"),
        "setVolume" if v.as_u64().is_some_and(|x| x <= 100) => {
            ("set-sink-volume", format!("{v}%"), "volume")
        }
        _ => return Err(io::Error::other("Invalid audio setting")),
    };
    client("pactl", &[action, name, &value])?;
    if snapshot(addr)?[field] != *v {
        return Err(io::Error::other("Audio server did not confirm the change"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_attenuated_playback_linked_to_headphones() {
        let graph = json!([{"id":2,"info":{"props":{"node.name":"speaker","media.class":"Audio/Sink"}}},{"id":3,"info":{"props":{"node.name":"hp","media.class":"Audio/Sink"}}},{"id":9,"info":{"props":{"media.class":"Stream/Output/Audio","object.serial":33},"params":{"Props":[{"volume":0.003906,"channelVolumes":[1,1]}]}}},{"type":"PipeWire:Interface:Link","info":{"input-node-id":3,"output-node-id":9}}]);
        assert_eq!(streams(graph.as_array().unwrap(), "hp")[0]["serial"], 33);
        assert!(streams(graph.as_array().unwrap(), "speaker").is_empty());
    }
}
