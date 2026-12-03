use compuse_companion::{
    AttentionPolicy, Author, Clock, Companion, ItemKind, Observation, SourceKind,
};

const AT: u64 = 1_796_029_200_000;

const CASES: &[(&str, bool, &str, Option<ItemKind>)] = &[
    (
        "other",
        false,
        "Can you cut this to 60 seconds and add captions? Need it by Friday",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "please send the invoice when you can",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Could you review my PR before tomorrow",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "need you to sign the contract by Thursday",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Don't forget to upload the final export",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "make sure you check the colour grade",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Would you be able to fix the intro music?",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "send me the raw files tomorrow",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Did you rotate the API keys for staging?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "What time works for the call on Wednesday?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "Which font did you use in the thumbnail?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "are we still on for lunch?",
        Some(ItemKind::Question),
    ),
    (
        "user",
        false,
        "I'll send it tomorrow",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "Will do, I'll have the edit ready by Friday",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "I will get back to you on pricing",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "let you know once it's rendered",
        Some(ItemKind::Commitment),
    ),
    ("user", false, "on it", Some(ItemKind::Commitment)),
    (
        "user",
        false,
        "We'll ship the fix next week",
        Some(ItemKind::Commitment),
    ),
    (
        "system",
        true,
        "Security alert: new sign-in to your account from Lisbon",
        Some(ItemKind::SecurityAlert),
    ),
    (
        "system",
        true,
        "Build failed: main #812",
        Some(ItemKind::Failure),
    ),
    (
        "system",
        true,
        "Your payment was declined",
        Some(ItemKind::Failure),
    ),
    (
        "system",
        true,
        "Your free trial ends on Thursday",
        Some(ItemKind::Deadline),
    ),
    (
        "system",
        true,
        "Invoice #331 is due by Friday",
        Some(ItemKind::Deadline),
    ),
    ("other", false, "haha nice", None),
    ("other", false, "lol can you believe this?", None),
    ("other", false, "thanks, looks great", None),
    ("other", false, "I watched it yesterday, so good", None),
    ("other", false, "ok", None),
    ("other", false, "the meeting went well", None),
    ("other", false, "sent!", None),
    ("user", false, "I'll be late, traffic", None),
    ("user", false, "haha I'll never understand that show", None),
    ("user", false, "thanks!", None),
    ("user", false, "what do you think?", None),
    ("system", true, "Your package was delivered", None),
    ("system", true, "All checks have passed", None),
    ("system", true, "Weekly digest: 5 new posts", None),
    (
        "other",
        false,
        "hey can u send over the logo files",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Pls fix the typo on slide 4",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "When you get a sec could you look at the draft",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "I need the edited reel by Monday morning",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Can you jump on a call at 3?",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Kindly share the updated quote",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Are we still on for lunch Thursday?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "Which version should go to the client?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "Did the payment go through on your side?",
        Some(ItemKind::Question),
    ),
    (
        "user",
        false,
        "I'll review it tonight",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "Will send the final cut by Friday",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "Sure, I'll book the studio for next week",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "let me check and get back to you",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "I'm going to finish the captions tomorrow",
        Some(ItemKind::Commitment),
    ),
    (
        "system",
        true,
        "Pipeline failed on branch release/2.1",
        Some(ItemKind::Failure),
    ),
    (
        "system",
        true,
        "Unusual sign-in activity detected on your account",
        Some(ItemKind::SecurityAlert),
    ),
    (
        "system",
        true,
        "Your subscription renews on Friday",
        Some(ItemKind::Deadline),
    ),
    (
        "system",
        true,
        "Reminder: tax filing is due by Monday",
        Some(ItemKind::Deadline),
    ),
    ("other", false, "haha that was a great video", None),
    ("other", false, "thanks so much, looks perfect", None),
    ("other", false, "I'll be there in 5", None),
    ("other", false, "you can see the river from the hotel", None),
    ("other", false, "ok", None),
    ("user", false, "I'll think about it", None),
    ("user", false, "we'll see", None),
    ("user", false, "I will never forget that trip", None),
    ("user", false, "sounds good", None),
    ("system", true, "Build succeeded for main", None),
    ("system", true, "Your order has shipped", None),
    ("system", true, "New follower: @sam", None),
];

fn detect(author: &str, notification: bool, text: &str) -> Vec<ItemKind> {
    let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
    let author = match author {
        "user" => Author::User,
        "system" => Author::System,
        _ => Author::Other("Alex".to_owned()),
    };
    let source = if notification {
        SourceKind::Notification
    } else {
        SourceKind::Screen
    };
    companion.observe(&Observation::new(
        AT, source, "Chat", "thread", author, text,
    ));
    companion.world().items().map(|item| item.kind).collect()
}

const HELD_OUT: &[(&str, bool, &str, Option<ItemKind>)] = &[
    (
        "other",
        false,
        "could u resend the contract, the link expired",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Please approve the timesheet before Friday",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "we need a rough cut by Wednesday",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Can you add subtitles in Spanish too?",
        Some(ItemKind::Request),
    ),
    (
        "other",
        false,
        "Have you had a chance to look at the mockups?",
        Some(ItemKind::Question),
    ),
    (
        "other",
        false,
        "Where did you save the project file?",
        Some(ItemKind::Question),
    ),
    (
        "user",
        false,
        "I'll email the client first thing tomorrow",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "Leave it with me",
        Some(ItemKind::Commitment),
    ),
    (
        "user",
        false,
        "We'll ship the fix on Monday",
        Some(ItemKind::Commitment),
    ),
    (
        "system",
        true,
        "Deployment failed: api-gateway",
        Some(ItemKind::Failure),
    ),
    (
        "system",
        true,
        "Suspicious login attempt blocked",
        Some(ItemKind::SecurityAlert),
    ),
    (
        "system",
        true,
        "Your domain expires on Thursday",
        Some(ItemKind::Deadline),
    ),
    ("other", false, "lol no way", None),
    ("other", false, "that edit looked amazing", None),
    ("other", false, "I'll grab coffee, back soon", None),
    ("user", false, "I won't make it today, sorry", None),
    ("user", false, "haha ok", None),
    ("system", true, "Tests passed on main", None),
    ("system", true, "Sam liked your photo", None),
    ("other", false, "good morning!", None),
];

struct Score {
    precision: f64,
    recall: f64,
    misses: Vec<String>,
}

fn score(cases: &[(&str, bool, &str, Option<ItemKind>)], name: &str) -> Score {
    let (mut true_positive, mut false_positive, mut false_negative) = (0u32, 0u32, 0u32);
    let mut misses = Vec::new();
    for (author, notification, text, expected) in cases {
        let found = detect(author, *notification, text);
        match expected {
            Some(kind) if found.contains(kind) => {
                true_positive += 1;
                false_positive += u32::try_from(found.len() - 1).unwrap();
            }
            Some(_) => {
                false_negative += 1;
                false_positive += u32::try_from(found.len()).unwrap();
                misses.push(format!("missed: {text} -> {found:?}"));
            }
            None => {
                false_positive += u32::try_from(found.len()).unwrap();
                if !found.is_empty() {
                    misses.push(format!("false alarm: {text} -> {found:?}"));
                }
            }
        }
    }
    let precision = f64::from(true_positive) / f64::from(true_positive + false_positive);
    let recall = f64::from(true_positive) / f64::from(true_positive + false_negative);
    println!(
        "{name}: precision {precision:.2} recall {recall:.2} (tp {true_positive} fp {false_positive} fn {false_negative})"
    );
    for miss in &misses {
        println!("  {miss}");
    }
    Score {
        precision,
        recall,
        misses,
    }
}

#[test]
fn detector_precision_and_recall_on_the_development_set() {
    let score = score(CASES, "development");
    assert!(score.precision >= 0.85, "{:#?}", score.misses);
    assert!(score.recall >= 0.85, "{:#?}", score.misses);
}

#[test]
fn detector_precision_and_recall_on_the_held_out_set() {
    let score = score(HELD_OUT, "held out");
    assert!(score.precision >= 0.70, "{:#?}", score.misses);
    assert!(score.recall >= 0.70, "{:#?}", score.misses);
}
