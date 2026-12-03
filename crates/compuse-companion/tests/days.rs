use std::path::Path;

use compuse_companion::{AttentionPolicy, DayScore, DayScript, run_day};

fn load_days() -> Vec<DayScript> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("days");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap())
        .collect()
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        f64::from(u32::try_from(numerator).unwrap())
            / f64::from(u32::try_from(denominator).unwrap())
    }
}

#[test]
fn scripted_days_meet_the_base_layer_targets() {
    let policy = AttentionPolicy::default();
    let scores: Vec<DayScore> = load_days()
        .iter()
        .map(|day| run_day(day, policy).unwrap())
        .collect();
    let mut total = DayScore::default();
    for score in &scores {
        println!(
            "{}: found {}/{}, surfacing precision {:.2}, interrupts {}, max/hour {}, max/item {}, closures {}/{}, median minutes to surface {:?}",
            score.name,
            score.found,
            score.expected,
            ratio(score.useful_surfacings, score.surfacings),
            score.interrupts,
            score.max_interrupts_in_an_hour,
            score.max_interrupts_for_one_item,
            score.closures_correct,
            score.closures_checked,
            {
                let mut minutes = score.minutes_to_surface.clone();
                minutes.sort_unstable();
                minutes.get(minutes.len() / 2).copied()
            }
        );
        for line in score
            .missed
            .iter()
            .map(|m| format!("missed {m}"))
            .chain(score.unexpected.iter().map(|u| format!("unexpected {u}")))
            .chain(score.unwanted.iter().map(|u| format!("unwanted {u}")))
            .chain(score.late.iter().map(|l| format!("late {l}")))
            .chain(
                score
                    .wrong_closures
                    .iter()
                    .map(|w| format!("wrong closure {w}")),
            )
        {
            println!("  {line}");
        }
        total.expected += score.expected;
        total.found += score.found;
        total.surfacings += score.surfacings;
        total.useful_surfacings += score.useful_surfacings;
        total.closures_checked += score.closures_checked;
        total.closures_correct += score.closures_correct;
        total.late.extend(score.late.iter().cloned());
        total.unexpected.extend(score.unexpected.iter().cloned());
        total.max_interrupts_for_one_item = total
            .max_interrupts_for_one_item
            .max(score.max_interrupts_for_one_item);
        total.interrupts += score.interrupts;
        total.max_interrupts_in_an_hour = total
            .max_interrupts_in_an_hour
            .max(score.max_interrupts_in_an_hour);
    }
    let recall = ratio(total.found, total.expected);
    let precision = ratio(total.useful_surfacings, total.surfacings);
    let closures = ratio(total.closures_correct, total.closures_checked);
    println!(
        "TOTAL: item recall {recall:.2}, surfacing precision {precision:.2}, closure accuracy {closures:.2}, late or never {}, unexpected items {}, max interrupts in an hour {}, max interrupts for one item {}, total interrupts {}",
        total.late.len(),
        total.unexpected.len(),
        total.max_interrupts_in_an_hour,
        total.max_interrupts_for_one_item,
        total.interrupts
    );
    assert!(recall >= 0.9);
    assert!(precision >= 0.8);
    assert!(closures >= 0.9);
    assert!(total.late.is_empty(), "{:#?}", total.late);
    assert!(total.unexpected.is_empty(), "{:#?}", total.unexpected);
    assert!(total.max_interrupts_in_an_hour <= policy.max_interruptions_per_hour + 1);
    assert!(total.max_interrupts_for_one_item <= policy.max_reminders_per_item + 1);
}
