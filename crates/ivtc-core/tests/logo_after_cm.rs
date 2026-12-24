use ivtc_core::features::{LOGO, REST, TELOP, ZONES, Zone, ZonedComb, ZonedFeatures};
use ivtc_core::harness::trace;

const DATA: &str = include_str!("data_logo_after_cm.csv");
const FIRST_FRAME: usize = 60;
/// 録画で除外が無いときに、新しい位相に切り直せたフレームは 159 である。
const RELOCK_BY: usize = 175;

fn comb(rest: f64, telop: bool, logo: bool) -> ZonedComb {
    let mut zones = [Zone::default(); ZONES];
    let evidence = |on: bool| if on { 1.0 } else { 0.0 };
    for (zone, value) in [
        (REST, rest),
        (TELOP, evidence(telop)),
        (LOGO, evidence(logo)),
    ] {
        zones[zone] = Zone {
            sum: value * 10.0,
            area: 100.0,
            max_block: value,
        };
    }
    ZonedComb(zones)
}

fn recording() -> Vec<ZonedFeatures> {
    DATA.lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .map(|line| {
            let v: Vec<f64> = line.split(',').map(|v| v.parse().unwrap()).collect();
            ZonedFeatures {
                comb_c: comb(v[0], v[3] > 0.0, v[4] > 0.0),
                comb_p: Some(comb(v[1], v[3] > 0.0, v[4] > 0.0)),
                sad_frame: Some(v[2]),
            }
        })
        .collect()
}

#[test]
fn the_phase_after_a_cm_is_found_even_when_an_exclusion_starts() {
    let traces = trace(recording());
    // 位相は先頭からのフレーム番号の余りなので、切り出した位置の分をずらす。
    let expected = (3 + 5 - FIRST_FRAME % 5) % 5;

    assert_eq!(traces[RELOCK_BY - FIRST_FRAME].state, Some(expected));
}
