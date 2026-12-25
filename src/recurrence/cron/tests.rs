use super::*;
use crate::recurrence::Transition;
use alloc::{format, vec, vec::Vec};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Class {
    Ok,
    Invalid,
    Unsupported,
}
use Class::*;

fn class(dialect: Dialect, text: &str) -> Class {
    match Cron::parse(dialect, text) {
        core::result::Result::Ok(_) => Ok,
        Err(Error::Invalid(_)) => Invalid,
        Err(Error::Unsupported(_)) => Unsupported,
        Err(e) => panic!("{text:?}: unexpected {e:?}"),
    }
}

fn check(dialect: Dialect, cases: &[(&str, Class)]) {
    let wrong: Vec<_> = cases
        .iter()
        .map(|&(text, expected)| (text, expected, class(dialect, text)))
        .filter(|(_, expected, actual)| expected != actual)
        .collect();
    assert!(
        wrong.is_empty(),
        "{dialect:?} (text, expected, actual): {wrong:#?}"
    );
}

#[test]
fn posix_grammar() {
    check(
        Dialect::Posix2017,
        &[
            ("0 0 * * *", Ok),
            ("  0\t0 * * *  ", Ok),
            ("00 05 1,15 1-6 0-6", Ok),
            ("*/5 * * * *", Invalid),
            ("5-1 * * * *", Unsupported),
            ("5-1 * * * 7", Invalid),
            ("0 0 * * 7", Invalid),
            ("0 0 * * mon", Invalid),
            ("0 0 0 * *", Invalid),
            ("0 0 * *", Invalid),
            ("1,,2 * * * *", Invalid),
            ("1-2-3 * * * *", Invalid),
        ],
    );
}

#[test]
fn vixie_grammar() {
    check(
        Dialect::Vixie,
        &[
            ("*/15 * * * *", Ok),
            ("*,5 * * * *", Ok),
            ("10-12/5 * * * *", Ok),
            ("0 0 1 jan-MAR mon", Ok),
            ("0 0 * * 7", Ok),
            ("@daily", Ok),
            (" @hourly ", Ok),
            ("5/15 * * * *", Invalid),
            ("1-5/0 * * * *", Invalid),
            ("* * 0 * *", Invalid),
            ("0 0 L * *", Invalid),
            ("0 0 1 january *", Invalid),
            ("99;2 * * * *", Invalid),
            ("1-99-2 * * * *", Invalid),
            ("1,, * * * *", Invalid),
            ("1, * * * *", Invalid),
            ("*/ * * * *", Invalid),
            ("*/x * * * *", Invalid),
            ("0 0 * *", Invalid),
            ("@DAILY", Invalid),
            ("@sometimes", Invalid),
            ("5-1 * * * 99", Invalid),
            ("*/60 * * * *", Unsupported),
            ("0-10/20 * * * *", Unsupported),
            ("5-1 * * * *", Unsupported),
            ("1;2 * * * *", Unsupported),
            ("1-2-99 * * * *", Unsupported),
            ("*5 * * * *", Unsupported),
            ("*-5 * * * *", Unsupported),
            ("0 0 $ * *", Unsupported),
            ("0 0 ? * *", Invalid),
            (";a * * * *", Invalid),
            ("*/; * * * *", Invalid),
            ("1-; * * * *", Invalid),
            ("1;x * * * *", Unsupported),
            ("*/5x; * * * *", Invalid),
            ("0 0 1,$ * *", Invalid),
            ("~ * * * *", Unsupported),
            ("00000000000 * * * *", Unsupported),
            ("@reboot", Unsupported),
        ],
    );
}

#[test]
fn quartz_grammar() {
    check(
        Dialect::Quartz,
        &[
            ("0 0 12 * * ?", Ok),
            ("0 0 12 ? * mon", Ok),
            ("0 0 12 L * ?", Ok),
            ("0 0 12 L-3 * ?", Ok),
            ("0 0 12 LW * ?", Ok),
            ("0 0 12 15W * ?", Ok),
            ("0 0 12 ? * 6L", Ok),
            ("0 0 12 ? * FRI#3", Ok),
            ("0 0 12 ? * L", Ok),
            ("0 */0 * ? * *", Ok),
            ("0 5/15 * ? * *", Ok),
            ("0 0 22-2 ? * *", Ok),
            ("0 0 12 ? * 1 2025-2030/2", Ok),
            ("0 0 12 * * *", Invalid),
            ("0 0 12 ? * ?", Invalid),
            ("0 0 12 L-31 * ?", Invalid),
            ("0 0 12 32W * ?", Invalid),
            ("0 0 12 ? * 2#6", Invalid),
            ("0 0 12 ? * 0L", Invalid),
            ("0 0 12 ? * FOO", Invalid),
            ("0 0 12 ? * MON-6", Invalid),
            ("0 0 12 ? 1-MAR *", Invalid),
            ("0 0 12 ? * MON-FRI/2", Unsupported),
            ("0 0 12 ? JAN/2 *", Unsupported),
            ("0 0 12 ? * 1 2025-2020", Invalid),
            ("0 */60 * ? * *", Invalid),
            ("0 0 12 ? *", Invalid),
            ("0 0 12 ?,1 * ?", Invalid),
            ("0 0 12 * * ? $", Invalid),
            ("0 0 12 L-28 * ?", Unsupported),
            ("0 0 12 30W * ?", Unsupported),
            ("0 0 12 ? * 1,6L", Unsupported),
            ("0 0 12 L,5 * ?", Unsupported),
            ("0 0 12 ? * MONDAY", Unsupported),
            ("0 0 12 ? * 1 1969", Unsupported),
            ("0 0 12 ? * 1 2025 x", Unsupported),
            ("0 0 1-5/0 ? * *", Unsupported),
            ("0 0 22-2/2 ? * *", Unsupported),
            ("0 0 12 ? * 1 */0", Unsupported),
            // Invalid dominates an earlier unsupported part.
            ("0 0 12 L-28 * ? 2025-2020", Invalid),
            ("* * 0 ? * --,6L 2030", Invalid),
            ("* * 0 L-1,-- * ? 2030", Invalid),
            ("* * 0 ? * 6#x", Unsupported),
            ("* * 0 ? * 1-2#3", Unsupported),
            ("* * 0 L-x * ?", Invalid),
            // A special form beside an operand does not excuse the operand
            // (docs/cron.md: any Invalid part makes the result Invalid).
            // Hour 99 is outside 0-23.
            ("0 0 99/L ? * 2", Invalid),
            // Hours have no names, so FOO is neither a number nor a name.
            ("0 0 FOO/L ? * 2", Invalid),
            // Day of month 99 is outside 1-31.
            ("0 0 12 99/W * ?", Invalid),
            // Hour 99 is outside 0-23, in a range with too many ends.
            ("0 0 99-5-3L ? * 2", Invalid),
            // Year ranges must be ascending.
            ("0 0 12 ? * 1 2030-2020/L", Invalid),
            // Valid operands leave the special form Unsupported.
            ("0 0 12/L ? * 2", Unsupported),
            ("0 0 1-5/L ? * 2", Unsupported),
            ("0 0 1-5-3L ? * 2", Unsupported),
            ("0 0 */W ? * 2", Unsupported),
        ],
    );
}

#[test]
fn eventbridge_grammar() {
    check(
        Dialect::EventBridge,
        &[
            ("cron(0 12 * * ? *)", Ok),
            ("  cron(0 12 * * ? *)\t", Ok),
            ("cron(0 12 0W * ? *)", Invalid),
            ("cron(0 12 32W * ? *)", Unsupported),
            ("cron(0 10 ? * MONDAY *)", Unsupported),
            ("cron(0 10 1 JANUARY ? *)", Unsupported),
            ("0 12 * * ? *", Ok),
            ("cron(0 12 ? * MON-FRI *)", Ok),
            ("cron(15 10 ? * 6L 2019-2022)", Ok),
            ("cron(0 22-2 * * ? *)", Ok),
            ("cron(0/10 * ? * 3#2 *)", Ok),
            ("cron(0 12 * * ? *", Invalid),
            ("cron (0 12 * * ? *)", Invalid),
            ("cron(0 12 * * * *)", Invalid),
            ("cron(0 12 * * ? 2200)", Invalid),
            ("cron(0 12 ? * 1/2 *)", Invalid),
            ("cron(0 12 * * ? * *)", Invalid),
            ("cron(0 12 ? * mon *)", Unsupported),
            ("cron(0 12 ? * ? *)", Unsupported),
            ("cron(0 12 L-2 * ? *)", Unsupported),
            ("cron(0 12 LW * ? *)", Unsupported),
            ("cron(0 0 25-5 * ? *)", Unsupported),
            ("cron(*/60 * * * ? *)", Unsupported),
            ("cron(0 22-2/2 * * ? *)", Unsupported),
            ("cron(0 12 ? * mon 2200)", Invalid),
            // Hour 99 is outside 0-23.
            ("0 99/L ? * 2 *", Invalid),
            // EventBridge years outside 1970-2199 are Invalid.
            ("0 0 ? * 2 1969/L", Invalid),
            ("0 12/L ? * 2 *", Unsupported),
        ],
    );
}

/// `shape` as one field of a valid expression, for every field of both
/// guides. `~` in the shape stands for a number valid in that field.
fn in_every_field(shape: &str) -> Vec<(Dialect, usize, String)> {
    let quartz = ["0", "0", "0", "?", "1", "2", "2030"];
    let mut out = Vec::new();
    for (dialect, base) in [
        (Dialect::Quartz, &quartz[..]),
        (Dialect::EventBridge, &quartz[1..]),
    ] {
        for i in 0..base.len() {
            // Fields counted from the end: 0 year, 1 weekday, 3 day.
            let place = base.len() - 1 - i;
            let mut fields = base.to_vec();
            let field = shape.replace('~', if place == 0 { "2030" } else { "2" });
            fields[i] = &field;
            if place == 3 {
                fields[i + 2] = "?";
            }
            out.push((dialect, place, fields.join(" ")));
        }
    }
    out
}

/// Checks each of the shapes, separated by spaces, first and last in a
/// list and, if `alone`, as the whole field. Lowercase letters never change
/// a class other than `Ok`.
fn check_shapes(shapes: &[&str], alone: bool, expected: impl Fn(Dialect, usize) -> Class) {
    let mut wrong = Vec::new();
    for shape in shapes.iter().flat_map(|group| group.split(' ')) {
        let mut positions = vec![format!("{shape},~"), format!("~,{shape}")];
        if alone {
            positions.push(shape.to_string());
        }
        for (dialect, place, text) in positions.iter().flat_map(|p| in_every_field(p)) {
            let expected = expected(dialect, place);
            for text in [text.to_ascii_lowercase(), text] {
                let actual = class(dialect, &text);
                if actual != expected {
                    wrong.push((dialect, text, expected, actual));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "(dialect, text, expected, actual): {wrong:#?}"
    );
}

#[test]
fn guide_shapes_invalid_in_every_field() {
    check_shapes(
        &[
            // Runs that are not a number, name, long name or special token.
            "XL LON L0 LL WL WW 0LL 1LW HW 1A MON1 MON1L",
            // `*` joined to other text or as a range end.
            "W* *L *XL *~ ~* ** *-~ *-W *-# ~-* L-* #-*",
            // More than two ends without a special token or `#`.
            "~-~-~ ~-~-~-~ ~-~-~/L",
            // More than one `/`.
            "~/2/2 ~/2/L ~/L/2 L/L/L #/#/# ~//",
            // A missing value, range end or step.
            "- / -~ ~- -L L- -# #- L-- ~--# /~ /L /# ~/ */ L/ #/ -L/2 ~-/#",
            // Steps that are not a number, a special token or a `#` operand.
            "~/XL ~/LL ~/WL */XL L/XL #/WL ~/* L/* #/* ~/JAN L/JAN #/MON",
            "*/JANL */MONDAY ~/1-2 */L-1 L/1-2 #/1-2 ~/-L ~/L- ~/2#1-3",
            // An Invalid operand beside an Unsupported one.
            "XL-# #-XL XL-L L-XL ~-L-XL XL-#-~ ~-L-* XL/# XL/L CAL-# WW/#",
            "FOO/2#2 LW*- L-W*",
            // Empty items.
            "~, ,~ ~,,L",
        ],
        true,
        |_, _| Invalid,
    );
    // `?` is valid only as a whole day field.
    check_shapes(&["? ~/? L-? #-?"], false, |_, _| Invalid);
}

#[test]
fn guide_shapes_unsupported_in_every_list() {
    check_shapes(
        &[
            // Special tokens, whatever number they hold.
            "L W LW 2L 2W 0L 0W 99L 99W MONL SATW",
            // Operands with `#` are not checked further.
            "# #0 #99 2# 2#99 2#3#4 W#0 L#2 2L#2 XL#2 FOO# *# *#*",
            // Ranges with such an end, of any length.
            "L-~ ~-L L-W ~-# #-~ #-# *#-~ ~-L-~ ~-~-L ~-#-~ L-L-L-L",
        ],
        false,
        |_, _| Unsupported,
    );
}

#[test]
fn guide_steps_beside_unsupported_operands() {
    check_shapes(
        &[
            "~/L ~/W ~/2L ~/99W ~/MONL ~/# ~/2#2 ~/FOO# ~/*# */L */# ~-~/L ~-~/#",
            // The step limit does not apply beside an Unsupported operand.
            "L/~ L/0 L/99 L/9999 #/0 #/99 MONL/99 ~-L/99 ~-L-~/99 ~-#/99",
            "L/L #/# L/# #/L",
        ],
        true,
        |dialect, place| match (dialect, place) {
            // EventBridge day of week accepts no step.
            (Dialect::EventBridge, 1) => Invalid,
            _ => Unsupported,
        },
    );
}

#[test]
fn quartz_names_and_steps() {
    check(
        Dialect::Quartz,
        &[
            // A long name starts with a name of its own field.
            ("0 0 0 ? * JULL", Invalid),
            ("0 0 0 ? JULL 2", Unsupported),
            ("0 0 0 ? JUL1 2", Invalid),
            ("0 0 0 ? MONDAY 2", Invalid),
            ("0 0 MONDAY ? * 2", Invalid),
            ("0 0 0 ? JANUARY-L 2", Unsupported),
            ("0 0 0 ? JANUARY-FOO 2", Invalid),
            ("0 0 0 ? JAN-FEBRUARY-MAR 2", Invalid),
            ("0 0 0 ? * MONDAYL", Unsupported),
            ("0 0 0 ? * FOOL", Invalid),
            ("0 0 0 ? * 1WL", Invalid),
            ("0 0 0 ? * 8L", Invalid),
            ("0 0 0 ? * MONW", Unsupported),
            // Neither a name nor a long name is a step.
            ("0 0 0 ? */JUL 2", Invalid),
            ("0 0 0 ? * */JUL", Invalid),
            ("0 0 0 ? * */MONL", Unsupported),
            ("0 0 0 ? */JANL 2", Invalid),
            // Mixed ends stay Invalid beside an Unsupported step.
            ("0 0 0 ? 2-JAN/L 2", Invalid),
            ("0 0 0 ? 2-JAN/# 2", Invalid),
            ("0 0 0 ? JAN-2/2 2", Invalid),
            // The limit applies after `*`, a number or a name.
            ("0 0 0 ? 2/12 2", Ok),
            ("0 0 0 ? 2/13 2", Invalid),
            ("0 0 0 ? */13 2", Invalid),
            ("0 0 0 ? JAN/12 2", Unsupported),
            ("0 0 0 ? JAN/13 2", Invalid),
            ("0 0 0 ? JAN/0 2", Unsupported),
            ("0 0 0 ? JAN-MAR/13 2", Unsupported),
            ("0 0 0 ? JANUARY/13 2", Unsupported),
            ("0 0 0 ? 1-3/13 2", Ok),
            ("0 0 0 ? * MONDAY/8", Unsupported),
            ("0 0 0 ? * MON/8", Invalid),
            // Year ranges must be ascending whatever the step.
            ("0 0 0 ? * 2 2030-2020/0", Invalid),
            ("0 0 0 ? * 2 2030-2020/2", Invalid),
            ("0 0 0 ? * 2 2030-2020/#", Invalid),
            ("0 0 0 ? * 2 2300-2020", Invalid),
            ("0 0 0 ? * 2 2020-1969", Invalid),
            (
                "0 0 0 ? * 2 200000000000000000000-100000000000000000000",
                Invalid,
            ),
            ("0 0 0 ? * 2 1960-02030", Unsupported),
            ("0 0 0 ? * 2 1969/9999", Unsupported),
            ("0 0 0 ? * 2 2020-2030/0", Unsupported),
            ("0 0 0 ? * 2 2020/9999", Ok),
        ],
    );
}

#[test]
fn nth_weekday_forms() {
    // `n` and `k` of a whole day-of-week field, the same in both guides.
    let cases = [
        ("2#5", Ok),
        ("MON#1", Ok),
        ("02#01", Ok),
        ("2#0", Invalid),
        ("2#6", Invalid),
        ("0#2", Invalid),
        ("8#2", Invalid),
        ("A#2", Invalid),
        ("S#2", Invalid),
        ("W6#3", Invalid),
        ("XL#2", Invalid),
        ("LL#2", Invalid),
        ("1LW#2", Invalid),
        ("3THU#3", Invalid),
        ("71UU0#3", Invalid),
        ("JAN#2", Invalid),
        ("MONDAY#2", Unsupported),
        ("MONDAY#6", Invalid),
        ("MONDAYL#2", Unsupported),
        ("MONDAYL#0", Invalid),
        // A special token is not an `n`, so the field is a list.
        ("W#0", Unsupported),
        ("L#9", Unsupported),
        ("LW#2", Unsupported),
        ("0L#9", Unsupported),
        ("MONL#9", Unsupported),
        // Neither is anything but one run, nor `k` other than digits.
        ("#2", Unsupported),
        ("*#9", Unsupported),
        ("2#", Unsupported),
        ("2#X", Unsupported),
        ("2#3#9", Unsupported),
        ("1-2#9", Unsupported),
        ("9-2#3", Invalid),
        ("2#9,3", Unsupported),
        ("2#1,8", Invalid),
        ("2#1,", Invalid),
        ("2#1/2/2", Invalid),
    ];
    for (field, expected) in cases {
        check(
            Dialect::Quartz,
            &[(&format!("0 0 0 ? * {field}"), expected)],
        );
        check(
            Dialect::EventBridge,
            &[(&format!("0 0 ? * {field} *"), expected)],
        );
    }
}

#[test]
fn eventbridge_names_and_steps() {
    check(
        Dialect::EventBridge,
        &[
            // Mixed ends and steps on names are defined here.
            ("0 0 ? 1-MAR 2 *", Ok),
            ("0 0 ? JAN/2 2 *", Ok),
            ("0 0 ? JAN-JUN/2 2 *", Ok),
            ("0 0 ? jan/2 2 *", Unsupported),
            ("0 0 ? JAN/13 2 *", Unsupported),
            ("0 0 ? JAN/0 2 *", Unsupported),
            ("0 0 ? 13/0 2 *", Invalid),
            ("0 0 ? 2-JAN/L 2 *", Unsupported),
            ("0 0 ? JULL 2 *", Unsupported),
            ("0 0 ? */JANL 2 *", Invalid),
            ("0 0 ? */janl 2 *", Invalid),
            // Every step in the day of week is Invalid.
            ("0 0 ? * L/2 *", Invalid),
            ("0 0 ? * MONDAY/2 *", Invalid),
            ("0 0 ? * 2#1/2 *", Invalid),
            ("0 0 ? * 2,#/# *", Invalid),
            ("0 0 ? * mon/2 *", Invalid),
            // Years outside 1970-2199 are Invalid beside anything.
            ("0 0 ? * 2 1/1#1", Invalid),
            ("0 0 ? * 2 2300-L", Invalid),
            ("0 0 ? * 2 2030-2020/L", Unsupported),
            ("0 0 ? * 2 2020/2200", Unsupported),
            // `L-n` and `LW` are read only as the whole day of month.
            ("0 0 L-2 * ? *", Unsupported),
            ("0 0 1,L-99 * ? *", Invalid),
            ("0 0 LW * ? *", Unsupported),
            ("0 0 l * ? *", Unsupported),
            ("0 0 lx * ? *", Invalid),
        ],
    );
}

/// Inputs on which an evaluator and a reader of docs/cron.md differed.
#[test]
fn guide_reported_inputs() {
    check(
        Dialect::Quartz,
        &[
            ("0 0 XL ? * 2", Invalid),
            ("0 0 LON ? * 2", Invalid),
            ("0 0 0 ? * JULL", Invalid),
            ("0 0 0 ? * */XL", Invalid),
            ("0 0 0 ? * */JUL", Invalid),
            ("0 0 0 ? * MONDAYL#0", Invalid),
            ("0 0 -# ? * 2", Invalid),
            ("0 0 -L ? * 2", Invalid),
            ("0 0 L/ ? * 2", Invalid),
            ("0 0 /# ? * 2", Invalid),
            ("0 0 FOO/2#2 ? * 2", Invalid),
            ("0 0 0 ? L/* 2", Invalid),
            ("0 0 0 ? L/JAN 2", Invalid),
            ("0 0 0 ? 2-JAN/L 2", Invalid),
            ("0 0 12 ? * 1 2030-2020/L", Invalid),
            ("0 0 0 ? * MONDAY#6", Invalid),
            ("0 0 0 ? L/0 2", Unsupported),
            ("0 0 0 ? WL 2", Invalid),
            ("0 0 0 ? WW 2", Invalid),
            ("0 0 0 ? LL 2", Invalid),
            ("0 0 0 ? * 0LL", Invalid),
            ("0 0 0 1LW * ?", Invalid),
            ("0 0 0 ? */JANL 2", Invalid),
            ("0 0 0 ? */L-1 2", Invalid),
            ("0 0 0 ? W* 2", Invalid),
            ("0 0 0 ? *XL 2", Invalid),
            ("0 0 0 ? *L 2", Invalid),
            ("0 0 0 ? *-W 2", Invalid),
            ("0 0 2-L-2 ? * 2", Unsupported),
            ("0 0 2-2-2 ? * 2", Invalid),
            ("0 0 2/2/L ? * 2", Invalid),
            ("0 0 0 ? #0 2", Unsupported),
            ("0 0 0 ? #99 2", Unsupported),
            ("0 0 0 ? 2#99 2", Unsupported),
            ("0 0 0 ? * S#2", Invalid),
            ("0 0 0 ? * A#2", Invalid),
            ("0 0 0 ? * W6#3", Invalid),
            ("0 0 0 ? * XL#2", Invalid),
            ("0 0 0 ? * W#0", Unsupported),
            ("0 0 0 ? L/99 2", Unsupported),
            ("0 0 0 ? * CAL-#", Invalid),
            ("0 0 0 ? * WW/#", Invalid),
            ("0 0 0 ? * #/WL", Invalid),
            ("0 0 0 ? * 1/-L", Invalid),
            ("0 30 1 LW*- * ?", Invalid),
            ("0 30 L1 W * ?", Invalid),
            ("0 30 1 HW * ?", Invalid),
            ("5 0 12 ? * 3THU#3", Invalid),
            ("0 30 1 aW * ?", Invalid),
            ("L L L L0 4 ?", Invalid),
            ("00   */7JUL #  ? * 1 71UU0#3", Invalid),
        ],
    );
    check(
        Dialect::EventBridge,
        &[
            ("0 0 ? * 2 1/1#1", Invalid),
            ("0 0 ? L/99 2 *", Unsupported),
            ("0 0 ? * 2 L/1", Unsupported),
            ("0 0 ? * L/2 *", Invalid),
            ("0 0 ? * MONDAY/2 *", Invalid),
            ("0 0 ? * 2#1/2 *", Invalid),
            ("0 0 3-L-8/15 * ? *", Unsupported),
        ],
    );
}

#[test]
fn kubernetes_grammar() {
    check(
        Dialect::Kubernetes,
        &[
            ("*/5 * * * *", Ok),
            ("1,,2 * * * *", Ok),
            ("+5 * * * *", Ok),
            ("5/15 * * * *", Ok),
            ("? ? ? ? ?", Ok),
            ("0 0 * * MON", Ok),
            ("0 0 * jan-Mar sun", Ok),
            ("@daily", Ok),
            ("0 0 * * 7", Invalid),
            ("5-1 * * * *", Invalid),
            ("1-2-3 * * * *", Invalid),
            ("1/2/3 * * * *", Invalid),
            ("*/0 * * * *", Invalid),
            ("9223372036854775808 * * * *", Invalid),
            ("TZ=UTC 0 0 * * *", Invalid),
            ("CRON_TZ=UTC 0 0 * * *", Invalid),
            (" @daily", Invalid),
            ("@daily ", Invalid),
            ("", Invalid),
            (", * * * *", Unsupported),
            ("*-5 * * * *", Unsupported),
            ("@every 1h", Unsupported),
            ("@every", Invalid),
        ],
    );
}

#[test]
fn input_limit_and_source() {
    let long = "0 ".repeat(600);
    assert_eq!(
        Cron::parse(Dialect::Vixie, &long).unwrap_err(),
        Error::InputLimit
    );
    let text = "  0 0 * * MON ";
    let cron = Cron::parse(Dialect::Vixie, text).unwrap();
    assert_eq!(cron.source(), text);
    assert_eq!(cron.dialect(), Dialect::Vixie);
}

fn at(s: &str) -> Instant {
    s.parse().unwrap()
}

fn next(dialect: Dialect, text: &str, after: &str) -> Next {
    let cron = Cron::parse(dialect, text).unwrap();
    cron.compile().unwrap().next(at(after), 100_000).unwrap()
}

fn next_at(dialect: Dialect, text: &str, after: &str) -> String {
    match next(dialect, text, after) {
        Next::At(t) => t.to_string(),
        other => panic!("{text:?}: {other:?}"),
    }
}

#[test]
fn day_rules_differ_by_dialect() {
    // 2025-01-01 is a Wednesday.
    let after = "20250101T000000Z";
    // Vixie: neither day field starred, so either matches.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 13 * fri", after),
        "20250103T000000Z"
    );
    // Vixie: `*/2` is starred, so both must match (odd day and Saturday).
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 */2 * 6", after),
        "20250111T000000Z"
    );
    // robfig: a step above one is not starred, so either matches.
    assert_eq!(
        next_at(Dialect::Kubernetes, "0 0 */2 * 6", after),
        "20250103T000000Z"
    );
    // POSIX: (month ∧ day of month) ∨ day of week. Monday 2025-01-06.
    assert_eq!(
        next_at(Dialect::Posix2017, "0 0 1 2 1", after),
        "20250106T000000Z"
    );
    // Vixie: month ∧ (day of month ∨ day of week). Saturday 2025-02-01.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 1 2 1", after),
        "20250201T000000Z"
    );
    // POSIX with only the day of week restricted.
    assert_eq!(
        next_at(Dialect::Posix2017, "0 0 * * 0", after),
        "20250105T000000Z"
    );
}

#[test]
fn quartz_day_forms() {
    let q = Dialect::Quartz;
    assert_eq!(
        next_at(q, "0 0 12 ? * 6#3", "20250101T000000Z"),
        "20250117T120000Z"
    );
    // 2025-02-15 is a Saturday.
    assert_eq!(
        next_at(q, "0 0 12 15W * ?", "20250201T000000Z"),
        "20250214T120000Z"
    );
    // 2025-03-01 is a Saturday; day 1 moves forward to Monday the 3rd.
    assert_eq!(
        next_at(q, "0 0 12 1W * ?", "20250220T000000Z"),
        "20250303T120000Z"
    );
    // 2025-08-31 is a Sunday.
    assert_eq!(
        next_at(q, "0 0 12 LW * ?", "20250801T000000Z"),
        "20250829T120000Z"
    );
    // 2027-02-28 is a Sunday and the last day; it moves back to Friday.
    assert_eq!(
        next_at(q, "0 0 12 28W * ?", "20270201T000000Z"),
        "20270226T120000Z"
    );
}

#[test]
fn quartz_last_forms() {
    let q = Dialect::Quartz;
    assert_eq!(
        next_at(q, "0 0 12 L-3 * ?", "20250201T000000Z"),
        "20250225T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 L * ?", "20240201T000000Z"),
        "20240229T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 ? * 2L", "20250101T000000Z"),
        "20250127T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 ? * L", "20250101T000000Z"),
        "20250104T120000Z"
    );
    // Day 28 nearest weekday: 2025-06-28 is a Saturday.
    assert_eq!(
        next_at(q, "0 0 12 28W * ?", "20250601T000000Z"),
        "20250627T120000Z"
    );
}

#[test]
fn quartz_wrapping_and_steps() {
    let q = Dialect::Quartz;
    let cron = Cron::parse(q, "0 0 22-2 ? * *").unwrap();
    let page = cron
        .compile()
        .unwrap()
        .between(
            at("20250101T000000Z")..at("20250102T000000Z"),
            Limits::default(),
        )
        .unwrap();
    let hours: Vec<String> = page.items.iter().map(|t| t.to_string()).collect();
    assert_eq!(
        hours,
        [
            "20250101T000000Z",
            "20250101T010000Z",
            "20250101T020000Z",
            "20250101T220000Z",
            "20250101T230000Z"
        ]
    );
    // `a/n` is `a-max/n`; `7/6` in months is July only.
    assert_eq!(
        next_at(q, "0 0 0 1 7/6 ?", "20250801T000000Z"),
        "20260701T000000Z"
    );
    assert_eq!(
        next_at(q, "0 5/15 * ? * *", "20250101T000550Z"),
        "20250101T002000Z"
    );
    // Wrapping days of the week: FRI-MON.
    assert_eq!(
        next_at(q, "0 0 0 ? * FRI-MON", "20250101T000000Z"),
        "20250103T000000Z"
    );
    // A wrapping range selects the values of its list and nothing else.
    for (range, list) in [
        ("0 0 0 30-2 * ?", "0 0 0 1,2,30,31 * ?"),
        ("0 0 0 ? 11-2 *", "0 0 0 ? 1,2,11,12 *"),
        ("0 0 0 ? * 6-2", "0 0 0 ? * 1,2,6,7"),
    ] {
        assert_eq!(
            Cron::parse(q, range).unwrap(),
            Cron::parse(q, list).unwrap(),
            "{range}"
        );
    }
}

#[test]
fn year_windows() {
    // Quartz never fires after 2199 even without a year field.
    assert_eq!(
        next(Dialect::Quartz, "0 0 0 1 1 ?", "21990101T000000Z"),
        Next::Exhausted
    );
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 1 1 ? 2030/50", "20250101T000000Z"),
        "20300101T000000Z"
    );
    assert_eq!(
        next(Dialect::Quartz, "0 0 0 1 1 ? 2030/50", "20300101T000000Z"),
        Next::At(at("20800101T000000Z"))
    );
    // Five-field profiles run to 9999.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 1 1 *", "21990101T000000Z"),
        "22000101T000000Z"
    );
    assert_eq!(
        next(Dialect::Vixie, "0 0 1 1 *", "99990101T000000Z"),
        Next::Exhausted
    );
}

#[test]
fn unsatisfiable_and_sparse() {
    assert_eq!(
        next(Dialect::Vixie, "0 0 30 2 *", "20250101T000000Z"),
        Next::Exhausted
    );
    assert_eq!(
        next(Dialect::Vixie, "0 0 31 4,6,9,11 *", "20250101T000000Z"),
        Next::Exhausted
    );
    // February 29 skips 2100; robfig's five-year horizon would miss this.
    assert_eq!(
        next_at(Dialect::Kubernetes, "0 0 29 2 *", "20970101T000000Z"),
        "21040229T000000Z"
    );
    // A fifth Thursday in February needs a Thursday February 29: 2024, 2052.
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 29 2 ? *", "20240301T000000Z"),
        "20280229T000000Z"
    );
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 ? 2 5#5 *", "20240301T000000Z"),
        "20520229T000000Z"
    );
}

#[test]
fn budget_and_queries() {
    let cron = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let plan = cron.compile().unwrap();
    assert_eq!(
        plan.next(at("20250101T000000Z"), 0),
        Err(Error::BudgetExceeded)
    );
    assert!(plan.matches(at("20250101T000100Z"), 10).unwrap());
    assert!(!plan.matches(at("20250101T000101Z"), 10).unwrap());
    let window = at("20250101T000000Z")..at("20250101T001000Z");
    let limits = Limits {
        work: 1000,
        items: 4,
    };
    let page = plan.between(window.clone(), limits).unwrap();
    assert_eq!(page.items.len(), 4);
    assert_eq!(page.more, Some(at("20250101T000300Z")));
    let rest = plan.resume(window, page.more.unwrap(), limits).unwrap();
    assert_eq!(rest.items.first(), Some(&at("20250101T000400Z")));
    // Unsatisfiable expressions exhaust the budget before the cycle ends.
    let never = Cron::parse(Dialect::Posix2017, "0 0 30 2 *").unwrap();
    assert_eq!(
        never.compile().unwrap().next(at("20250101T000000Z"), 100),
        Err(Error::BudgetExceeded)
    );
}

#[test]
fn local_labels() {
    let cron = Cron::parse(Dialect::Quartz, "30 15 10 ? * 6#2").unwrap();
    let label = LocalDateTime::new(2025, 1, 10, 10, 15, 30).unwrap();
    assert!(cron.matches_local(label));
    assert!(!cron.matches_local(LocalDateTime::new(2025, 1, 3, 10, 15, 30).unwrap()));
    let next = cron.next_local(label, 1000).unwrap().unwrap();
    assert_eq!(next.to_string(), "20250214T101530");
}

/// `next_local` agrees with a minute-by-minute scan.
#[test]
fn search_matches_scan() {
    let cases = [
        (Dialect::Vixie, "*/7 3-5 13 * fri"),
        (Dialect::Vixie, "0 0 */2 * 6"),
        (Dialect::Kubernetes, "15 */5 */3 * 1-2"),
        (Dialect::Posix2017, "0 12 1,31 1,3 0"),
        (Dialect::Quartz, "0 */20 1 LW * ?"),
        (Dialect::Quartz, "0 0 0 L-2 * ?"),
        (Dialect::EventBridge, "cron(10 22-2 1W * ? 2024-2026)"),
    ];
    for (dialect, text) in cases {
        let cron = Cron::parse(dialect, text).unwrap();
        for start in ["20240225T000000", "20241231T230000", "20250529T120000"] {
            let mut t: LocalDateTime = start.parse().unwrap();
            for _ in 0..4 {
                let found = cron.next_local(t, 1_000_000).unwrap().unwrap();
                let mut probe = t.0 + 60 - t.0.rem_euclid(60);
                while !cron.matches_local(LocalDateTime(probe)) {
                    probe += 60;
                    assert!(probe <= found.0, "{text}: scan passed {found}");
                }
                assert_eq!(probe, found.0, "{text} after {t}");
                t = found;
            }
        }
    }
}

fn zone_of(changes: &[Transition]) -> Zone {
    Zone::new("Test/Zone", "1", 0, changes).unwrap()
}

fn items(cron: &Cron, zone: &Zone, policy: Option<Policy>, from: &str, to: &str) -> Vec<String> {
    cron.compile_in(zone.clone(), policy)
        .unwrap()
        .between(at(from)..at(to), Limits::default())
        .unwrap()
        .items
        .iter()
        .map(|t| t.to_string())
        .collect()
}

#[test]
fn vixie_changes_below_three_hours() {
    // At 12:00Z the clock jumps from 12:00 to 14:00.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: 7200,
    }];
    let zone = zone_of(&changes);
    let fixed = Cron::parse(Dialect::Vixie, "30 12 * * *").unwrap();
    assert_eq!(
        items(&fixed, &zone, None, "20250101T000000Z", "20250103T000000Z"),
        ["20250101T120000Z", "20250102T103000Z"]
    );
    let wildcard = Cron::parse(Dialect::Vixie, "30 * * * *").unwrap();
    assert_eq!(
        items(
            &wildcard,
            &zone,
            None,
            "20250101T110000Z",
            "20250101T150000Z"
        ),
        [
            "20250101T113000Z",
            "20250101T123000Z",
            "20250101T133000Z",
            "20250101T143000Z"
        ]
    );
    // At 12:00Z the clock goes back from 12:00 to 10:00.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: -7200,
    }];
    let zone = zone_of(&changes);
    let fixed = Cron::parse(Dialect::Vixie, "30 11 * * *").unwrap();
    assert_eq!(
        items(&fixed, &zone, None, "20250101T000000Z", "20250102T000000Z"),
        ["20250101T113000Z"]
    );
    let wildcard = Cron::parse(Dialect::Vixie, "*/30 11 * * *").unwrap();
    assert_eq!(
        items(
            &wildcard,
            &zone,
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        [
            "20250101T110000Z",
            "20250101T113000Z",
            "20250101T130000Z",
            "20250101T133000Z"
        ]
    );
    // A caller policy replaces the daemon rule.
    assert_eq!(
        items(
            &fixed,
            &zone,
            Some(LITERAL_CLOCK),
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T113000Z", "20250101T133000Z"]
    );
}

#[test]
fn vixie_changes_of_three_hours_or_more() {
    let back = |offset| {
        [Transition {
            at: at("20250101T120000Z"),
            offset,
        }]
    };
    let fixed = Cron::parse(Dialect::Vixie, "30 10 * * *").unwrap();
    let wildcard = Cron::parse(Dialect::Vixie, "30 * * * *").unwrap();
    let changes = back(-10800);
    for cron in [&fixed, &wildcard] {
        let plan = cron.compile_in(zone_of(&changes), None).unwrap();
        assert!(matches!(
            plan.next(at("20250101T083000Z"), 1000),
            Err(Error::Unsupported(_))
        ));
        // Outside the window the change is irrelevant.
        assert!(plan.next(at("20250102T000000Z"), 1000).is_ok());
    }
    let changes = back(-14400);
    assert_eq!(
        items(
            &fixed,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T103000Z", "20250101T143000Z"]
    );
    // Exactly three hours forward follows the table below three hours.
    let changes = back(10800);
    let noon = Cron::parse(Dialect::Vixie, "30 13 * * *").unwrap();
    assert_eq!(
        items(
            &noon,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T120000Z"]
    );
    // More than three hours forward resets the clock: skip.
    let changes = back(14400);
    assert_eq!(
        items(
            &noon,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn default_policies() {
    // On 1 January at 12:00Z the clock jumps from 12:00 to 13:00. On
    // 5 January at 18:00Z it goes back from 19:00 to 18:00.
    let changes = [
        Transition {
            at: at("20250101T120000Z"),
            offset: 3600,
        },
        Transition {
            at: at("20250105T180000Z"),
            offset: 0,
        },
    ];
    let zone = zone_of(&changes);
    let run = |dialect, gap: &str, fold: &str| {
        let gap = Cron::parse(dialect, gap).unwrap();
        let fold = Cron::parse(dialect, fold).unwrap();
        (
            items(&gap, &zone, None, "20250101T000000Z", "20250102T000000Z"),
            items(&fold, &zone, None, "20250105T000000Z", "20250106T000000Z"),
        )
    };
    let (gap, fold) = run(Dialect::Posix2017, "30 12 * * *", "30 18 * * *");
    assert_eq!(gap, ["20250101T123000Z"]);
    assert_eq!(fold, ["20250105T173000Z"]);
    let (gap, fold) = run(Dialect::Quartz, "0 30 12 * * ?", "0 30 18 * * ?");
    assert!(gap.is_empty());
    assert_eq!(fold, ["20250105T183000Z"]);
    let (gap, fold) = run(Dialect::Kubernetes, "30 12 * * *", "30 18 * * *");
    assert!(gap.is_empty());
    assert_eq!(fold, ["20250105T173000Z", "20250105T183000Z"]);
    let eb = Cron::parse(Dialect::EventBridge, "cron(30 18 * * ? *)").unwrap();
    assert!(matches!(
        eb.compile_in(zone.clone(), None),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(
        items(
            &eb,
            &zone,
            Some(LITERAL_CLOCK),
            "20250105T000000Z",
            "20250106T000000Z"
        ),
        ["20250105T173000Z", "20250105T183000Z"]
    );
    // UTC needs no policy.
    assert!(eb.compile().is_ok());
}

#[test]
fn equal_instants_collapse() {
    // Every label in the gap maps to the change under Transition.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: 3600,
    }];
    let cron = Cron::parse(Dialect::Vixie, "*/10 12 * * *").unwrap();
    let policy = Policy {
        gap: Gap::Transition,
        overlap: Overlap::Earlier,
        ..PRE_TRANSITION
    };
    assert_eq!(
        items(
            &cron,
            &zone_of(&changes),
            Some(policy),
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T120000Z"]
    );
}

/// Regression: a search starting after the last second of a matching minute
/// gave up on the day instead of moving to the next matching hour.
#[test]
fn search_continues_to_next_hour() {
    assert_eq!(
        next_at(Dialect::Vixie, "0 1,2 * * *", "20250101T010000Z"),
        "20250101T020000Z"
    );
}

#[test]
fn rejected_years_cost_one_unit_each_within_the_window() {
    let cron = Cron::parse(Dialect::Quartz, "0 0 0 1 1 ? 2027").unwrap();
    let plan = cron.compile().unwrap();
    let start = at("20250101T000000Z");
    let fire = at("20270101T000000Z");
    // Reject 2025 and 2026, then inspect one day and its clock.
    assert_eq!(plan.next(start, 3), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(start, 4).unwrap(), Next::At(fire));
    assert!(!plan.matches(start, 1).unwrap());
    let limits = Limits { items: 1, work: 1 };
    assert_eq!(
        plan.between(start..fire, limits),
        Err(Error::BudgetExceeded)
    );
}

#[test]
fn temporal_grammar() {
    let long = |n: usize| alloc::format!("0 0 * * * # {}", "x".repeat(n));
    assert_eq!(class(Dialect::Temporal, &long(200)), Ok);
    assert_eq!(class(Dialect::Temporal, &long(201)), Invalid);
    check(
        Dialect::Temporal,
        &[
            // Field counts: five, with a year, with a second and a year.
            ("0 0 * * *", Ok),
            ("0 0 * * * *", Ok),
            ("0 0 * * * 2030", Ok),
            ("30 0 0 * * * 2030", Ok),
            ("0 0 * *", Invalid),
            ("0 0 0 * * * * *", Invalid),
            ("", Invalid),
            ("# only a comment", Invalid),
            // Whitespace is Unicode whitespace.
            ("\u{3000}0\t0 *\u{a0}* *\n", Ok),
            // Items.
            ("*/15 0 1,15 * 1-5", Ok),
            ("5/15 0-23/2 1-31/7 */3 0/2", Ok),
            ("05 +7 * * *", Ok),
            ("*/+5 * * * *", Ok),
            ("5-5 * * * *", Ok),
            ("60 * * * *", Invalid),
            ("* 24 * * *", Invalid),
            ("* * 0 * *", Invalid),
            ("* * 32 * *", Invalid),
            ("* * * 0 *", Invalid),
            ("* * * 13 *", Invalid),
            ("* * * * 8", Invalid),
            ("* * * * * 1999", Invalid),
            ("* * * * * 2101", Invalid),
            ("* * * * * 2000-2100/25", Ok),
            ("5-1 * * * *", Invalid),
            ("1-5-7 * * * *", Invalid),
            ("-5 * * * *", Invalid),
            ("5- * * * *", Invalid),
            ("1,,2 * * * *", Invalid),
            (", * * * *", Invalid),
            ("*5 * * * *", Invalid),
            ("*-5 * * * *", Invalid),
            // Steps.
            ("*/0 * * * *", Invalid),
            ("*/ * * * *", Invalid),
            ("/5 * * * *", Invalid),
            ("*/5/2 * * * *", Invalid),
            ("*/-5 * * * *", Invalid),
            ("*/x * * * *", Invalid),
            ("*/9223372036854775807 * * * *", Ok),
            ("*/9223372036854775808 * * * *", Invalid),
            ("*/99999999999999999999999 * * * *", Invalid),
            // Names are prefixes: three letters of a month, two of a weekday.
            ("0 0 * jan mo", Ok),
            ("0 0 * SEPT Thurs", Ok),
            ("0 0 * december-december sunday-saturday", Ok),
            ("0 0 * mar/3 mon-fri/2", Ok),
            ("0 0 * ja *", Invalid),
            ("0 0 * * s", Invalid),
            ("0 0 * * mondays", Invalid),
            ("0 0 * * fri-mon", Invalid),
            ("0 0 * dec-jan *", Invalid),
            ("0 0 jan * *", Invalid),
            ("0 0 * mon *", Invalid),
            ("0 0 * * jan", Invalid),
            // The server lower-cases U+0130 to `i`.
            ("0 0 * * fr\u{130}", Unsupported),
            ("0 0 * APR\u{130}L *", Unsupported),
            ("0 0 * * fr\u{130}x", Invalid),
            ("0 0 * * fr\u{131}", Invalid),
            ("60 0 * * fr\u{130}", Invalid),
            // Other cron syntax.
            ("0 0 ? * *", Invalid),
            ("0 0 L * *", Invalid),
            ("0 0 15W * *", Invalid),
            ("0 0 * * 5L", Invalid),
            ("0 0 * * 5#3", Ok),
            // Names of schedules, alone and in lower case.
            ("@yearly", Ok),
            ("@annually", Ok),
            ("@monthly", Ok),
            ("@weekly", Ok),
            ("@daily", Ok),
            ("@midnight", Ok),
            ("  @hourly  # on the hour", Ok),
            ("@HOURLY", Invalid),
            ("@hourly x", Invalid),
            ("@reboot", Invalid),
            // Zone prefix.
            ("CRON_TZ=Europe/London 0 0 * * *", Ok),
            ("TZ=UTC   @daily", Ok),
            ("TZ=UTC", Invalid),
            ("TZ=UTC\t0 0 * * *", Invalid),
            ("TZ= 0 0 * * *", Unsupported),
            ("TZ= 0 0 * *", Invalid),
            ("tz=UTC 0 0 * * *", Invalid),
            // `@every` has no fields.
            ("@every 1h", Unsupported),
            ("@every", Invalid),
            ("@every x", Invalid),
        ],
    );
}

/// See the reason codes in docs/host.md.
#[test]
fn year_outside_the_range_has_its_own_reason() {
    let error = |dialect, text: &str| Cron::parse(dialect, text).err();
    for year in ["1969", "2200", "2199-2200", "1969-1970", "2020,2200"] {
        assert_eq!(
            error(Dialect::EventBridge, &format!("0 0 1 1 ? {year}")),
            Some(Error::Invalid(Reason::CronYearRange)),
            "{year}"
        );
        assert_eq!(
            error(Dialect::Quartz, &format!("0 0 0 1 1 ? {year}")),
            Some(Error::Unsupported(Reason::CronYearRange)),
            "{year}"
        );
    }
    for (dialect, text) in [
        (Dialect::EventBridge, "60 0 1 1 ? 2025"),
        (Dialect::Quartz, "60 0 0 1 1 ? 2025"),
        (Dialect::Temporal, "0 0 1 1 * 1999"),
        (Dialect::Temporal, "0 0 1 1 * 2101"),
    ] {
        assert_eq!(
            error(dialect, text),
            Some(Error::Invalid(Reason::CronValueRange)),
            "{text}"
        );
    }
}

#[test]
fn temporal_source_zone_and_comment() {
    let text = " CRON_TZ=US/Pacific 55 55,57 5 2/2 * wed-thurs *  # explanation ";
    let cron = Cron::parse(Dialect::Temporal, text).unwrap();
    assert_eq!(cron.source(), text);
    assert_eq!(cron.zone_name(), Some("US/Pacific"));
    assert_eq!(cron.comment(), "explanation");
    assert_eq!(cron.compile().err(), Some(Error::MissingZone));
    let pacific = Zone::new("US/Pacific", "1", -28_800, &[]).unwrap();
    assert!(cron.compile_in(pacific, None).is_ok());
    let other = Zone::new("America/Los_Angeles", "1", -28_800, &[]).unwrap();
    assert_eq!(
        cron.compile_in(other, None).err(),
        Some(Error::Invalid(Reason::CronZoneConflict))
    );
    // The name runs from the first `=` to the first space.
    let cron = Cron::parse(Dialect::Temporal, "TZ=a=b#c 0 0 * * *").unwrap();
    assert_eq!(cron.zone_name(), Some("a=b#c"));
    assert_eq!(cron.comment(), "");
    let cron = Cron::parse(Dialect::Temporal, "0 0 * * 5#3").unwrap();
    assert_eq!((cron.zone_name(), cron.comment()), (None, "3"));
    // Other dialects have neither.
    let cron = Cron::parse(Dialect::Vixie, "0 0 * * 5").unwrap();
    assert_eq!((cron.zone_name(), cron.comment()), (None, ""));
}

/// The values of one field that a Temporal string selects, observed
/// through labels of January 2023, which starts on a Sunday.
fn temporal_values(text: &str, field: usize) -> Vec<u32> {
    let cron = Cron::parse(Dialect::Temporal, text).unwrap();
    let label = |v: u32| match field {
        0 => LocalDateTime::new(2023, 1, 1, 0, 0, v as u8),
        1 => LocalDateTime::new(2023, 1, 1, 0, v as u8, 0),
        2 => LocalDateTime::new(2023, 1, 1, v as u8, 0, 0),
        3 => LocalDateTime::new(2023, 1, v as u8, 0, 0, 0),
        4 => LocalDateTime::new(2023, v as u8, 1, 0, 0, 0),
        5 => LocalDateTime::new(2023, 1, 1 + v as u8, 0, 0, 0),
        _ => LocalDateTime::new(v as i32, 1, 1, 0, 0, 0),
    };
    let range = match field {
        0 | 1 => 0..60,
        2 => 0..24,
        3 => 1..32,
        4 => 1..13,
        5 => 0..7,
        _ => 1990..2111,
    };
    range
        .filter(|&v| cron.matches_local(label(v).unwrap()))
        .collect()
}

#[test]
fn temporal_field_positions_and_items() {
    // Five fields: minute first. Six: the last is the year, not a second.
    assert_eq!(temporal_values("7 * * * *", 1), [7]);
    assert_eq!(temporal_values("* * * * *", 0), [0]);
    assert_eq!(temporal_values("7 * * * * 2023", 1), [7]);
    assert_eq!(temporal_values("* * * * * 2023", 0), [0]);
    assert_eq!(temporal_values("0 0 1 1 * 2023", 6), [2023]);
    assert_eq!(
        temporal_values("0 0 1 1 * 2020-2023", 6),
        [2020, 2021, 2022, 2023]
    );
    // Seven fields: the first is the second.
    assert_eq!(temporal_values("7 0 * * * * *", 0), [7]);
    assert_eq!(temporal_values("* 7 * * * * *", 1), [7]);
    // A year of `*` is every year. A stepped star is the years 2000-2100.
    assert_eq!(temporal_values("0 0 1 1 * *", 6).len(), 121);
    assert_eq!(temporal_values("0 0 1 1 *", 6).len(), 121);
    assert_eq!(temporal_values("0 0 1 1 * */50", 6), [2000, 2050, 2100]);
    assert_eq!(temporal_values("0 0 1 1 * *,2000", 6).len(), 101);
    // Items.
    assert_eq!(temporal_values("0 */6 * * *", 2), [0, 6, 12, 18]);
    assert_eq!(temporal_values("0 5/6 * * *", 2), [5, 11, 17, 23]);
    assert_eq!(temporal_values("0 5-17/6 * * *", 2), [5, 11, 17]);
    assert_eq!(temporal_values("0 5 * * *", 2), [5]);
    assert_eq!(
        temporal_values("0 1-5/2,8-16/3,2 * * *", 2),
        [1, 2, 3, 5, 8, 11, 14]
    );
    assert_eq!(temporal_values("0 0 */10 * *", 3), [1, 11, 21, 31]);
    assert_eq!(temporal_values("0 0 1 */5 *", 4), [1, 6, 11]);
    assert_eq!(temporal_values("0 0 1 feb-apr *", 4), [2, 3, 4]);
    assert_eq!(temporal_values("0 0 1 oct/1 *", 4), [10, 11, 12]);
    // A step above the range keeps the first value. The server keeps only
    // the low 32 bits of a step, so it reads the first of these as `*`.
    assert_eq!(temporal_values("*/4294967296 0 * * *", 1), [0]);
    assert_eq!(temporal_values("5/4294967297 0 * * *", 1), [5]);
    assert_eq!(temporal_values("*/2147483648 0 * * *", 1), [0]);
    assert_eq!(temporal_values("*/9223372036854775807 0 * * *", 1), [0]);
}

#[test]
fn temporal_weekday_seven_is_sunday() {
    let days = |item: &str| temporal_values(&alloc::format!("0 0 * * {item}"), 5);
    assert_eq!(days("7"), [0]);
    assert_eq!(days("0"), [0]);
    assert_eq!(days("sun"), [0]);
    assert_eq!(days("5-7"), [0, 5, 6]);
    assert_eq!(days("0-7"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("*"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("7/2"), [0]);
    assert_eq!(days("5-7/2"), [0, 5]);
    assert_eq!(days("6-7/2"), [6]);
    assert_eq!(days("2-7/5"), [0, 2]);
    assert_eq!(days("1-7/2"), [0, 1, 3, 5]);
    assert_eq!(days("*/7"), [0]);
    assert_eq!(days("3/2"), [0, 3, 5]);
    assert_eq!(days("sa-7"), [0, 6]);
    // Server v1.33.0 drops Sunday from these four, which all run from 1
    // through 7 in steps of one.
    assert_eq!(days("1-7"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("1/1"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("1-7/1"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("mon-7"), [0, 1, 2, 3, 4, 5, 6]);
}

#[test]
fn temporal_conjoins_the_day_fields_where_vixie_does_not() {
    // Friday the 13th under Temporal. The 13th and every Friday under Vixie.
    let text = "0 0 13 * fri";
    let after = "20250601T000000Z";
    assert_eq!(next_at(Dialect::Temporal, text, after), "20250613T000000Z");
    assert_eq!(next_at(Dialect::Vixie, text, after), "20250606T000000Z");
    assert_eq!(
        next_at(Dialect::Temporal, text, "20250613T000000Z"),
        "20260213T000000Z"
    );
    // Names of schedules.
    let after = "20250115T103000Z";
    for (text, want) in [
        ("@yearly", "20260101T000000Z"),
        ("@annually", "20260101T000000Z"),
        ("@monthly", "20250201T000000Z"),
        ("@weekly", "20250119T000000Z"),
        ("@daily", "20250116T000000Z"),
        ("@midnight", "20250116T000000Z"),
        ("@hourly", "20250115T110000Z"),
    ] {
        assert_eq!(next_at(Dialect::Temporal, text, after), want, "{text}");
    }
    // The default policy in a zone is the literal clock.
    let changes = [
        Transition {
            at: at("20250309T070000Z"),
            offset: -14_400,
        },
        Transition {
            at: at("20251102T060000Z"),
            offset: -18_000,
        },
    ];
    let zone = Zone::new("America/New_York", "1", -18_000, &changes).unwrap();
    let cron = Cron::parse(Dialect::Temporal, "30 1,2 * * *").unwrap();
    assert_eq!(
        items(&cron, &zone, None, "20250309T000000Z", "20250310T000000Z"),
        ["20250309T063000Z"]
    );
    assert_eq!(
        items(&cron, &zone, None, "20251102T000000Z", "20251103T000000Z"),
        ["20251102T053000Z", "20251102T063000Z", "20251102T073000Z"]
    );
}

#[test]
fn question_mark_in_a_hash_operand_is_not_checked() {
    for (item, want) in [
        ("?#", Unsupported),
        ("#?", Unsupported),
        ("?#2", Unsupported),
        ("2/?#", Unsupported),
        ("1-?#", Unsupported),
        ("?#,2", Unsupported),
        // The rest of the item is still checked.
        ("?-#", Invalid),
        ("?/#", Invalid),
        ("#/?", Invalid),
        ("?#,?", Invalid),
        ("?", Invalid),
        ("2?", Invalid),
    ] {
        let hour = format!("0 0 {item} ? * 2");
        let month = format!("0 0 0 ? {item} 2");
        check(Dialect::Quartz, &[(&hour, want), (&month, want)]);
        let hour = format!("0 {item} ? * 2 *");
        check(Dialect::EventBridge, &[(&hour, want)]);
    }
}

// `previous`. Expected values come from docs/cron.md, "Previous occurrence",
// and a calendar.

const WORK: usize = 100_000;

/// The answer as text, or the error. Budgets are ample unless a test says so.
fn before(plan: &CronPlan, cursor: &str) -> Result<Option<String>, Error> {
    plan.previous(at(cursor), WORK).map(|found| match found {
        Next::At(t) => Some(t.to_string()),
        Next::Exhausted => None,
        Next::KnownEmpty => panic!("cron plans always have a rule"),
    })
}

fn at_text(s: &str) -> Result<Option<String>, Error> {
    core::result::Result::Ok(Some(s.to_string()))
}

const NONE: Result<Option<String>, Error> = core::result::Result::Ok(None);

/// Each answer is the cursor of the next query.
fn chain(plan: &CronPlan, cursor: &str, expected: &[&str]) {
    let mut cursor = cursor;
    for &want in expected {
        assert_eq!(before(plan, cursor), at_text(want), "before {cursor}");
        cursor = want;
    }
}

fn utc(dialect: Dialect, text: &str) -> CronPlan {
    Cron::parse(dialect, text).unwrap().compile().unwrap()
}

fn zoned(dialect: Dialect, text: &str, zone: &Zone, policy: Option<Policy>) -> CronPlan {
    let cron = Cron::parse(dialect, text).unwrap();
    cron.compile_in(zone.clone(), policy).unwrap()
}

fn gap(gap: Gap) -> Option<Policy> {
    Some(Policy {
        gap,
        ..PRE_TRANSITION
    })
}

fn overlap(overlap: Overlap) -> Option<Policy> {
    Some(Policy {
        overlap,
        ..PRE_TRANSITION
    })
}

fn change(at_: &str, offset: i32) -> Transition {
    Transition {
        at: at(at_),
        offset,
    }
}

fn new_york_2025() -> Zone {
    let changes = [
        change("20250309T070000Z", -14_400),
        change("20251102T060000Z", -18_000),
    ];
    Zone::new("America/New_York", "1", -18_000, &changes).unwrap()
}

fn lord_howe_2025() -> Zone {
    let changes = [change("20251004T153000Z", 39_600)];
    Zone::new("Australia/Lord_Howe", "1", 37_800, &changes).unwrap()
}

/// "Shared model": the clock fields backward, across minutes and hours. From
/// 10:00:15 the second 30 is in the hour before.
#[test]
fn previous_crosses_minutes_and_hours() {
    let plan = utc(Dialect::Quartz, "30 0,20 * ? * *");
    chain(
        &plan,
        "20250101T100015Z",
        &["20250101T092030Z", "20250101T090030Z", "20250101T082030Z"],
    );
    chain(&plan, "20250101T000030Z", &["20241231T232030Z"]);
}

/// docs/cron.md, "Previous occurrence", Examples: the rows in UTC.
#[test]
fn previous_examples_in_utc() {
    for (text, cursor, want) in [
        (
            "30 9 * * 1-5",
            "20250106T093000Z",
            at_text("20250103T093000Z"),
        ),
        (
            "0 0 29 2 *",
            "21040229T000000Z",
            at_text("20960229T000000Z"),
        ),
        ("0 0 1 1 *", "00010101T000001Z", at_text("00010101T000000Z")),
        ("0 0 1 1 *", "00010101T000000Z", NONE),
    ] {
        let plan = utc(Dialect::Posix2017, text);
        assert_eq!(before(&plan, cursor), want, "{text} before {cursor}");
    }
}

/// The zoned rows of the same table.
fn zoned_examples(ny: &Zone, lord_howe: &Zone) {
    let posix = Dialect::Posix2017;
    let noon = "20250309T120000Z";
    for (choice, cursor, want) in [
        (Gap::Skip, noon, at_text("20250308T073000Z")),
        (Gap::ShiftForward, noon, at_text("20250309T073000Z")),
        (Gap::ShiftBackward, noon, at_text("20250309T063000Z")),
        (Gap::Transition, noon, at_text("20250309T070000Z")),
        (Gap::Error, noon, Err(Error::MissingTime)),
        (Gap::Error, "20250309T063000Z", at_text("20250308T073000Z")),
    ] {
        let plan = zoned(posix, "30 2 * * *", ny, gap(choice));
        assert_eq!(before(&plan, cursor), want, "{choice:?} before {cursor}");
    }
    // 03:30 EDT is 07:30Z, which is l of the missing label 02:30.
    let plan = zoned(posix, "30 2,3 * * *", ny, gap(Gap::Error));
    chain(&plan, "20250309T073001Z", &["20250309T073000Z"]);
    assert_eq!(before(&plan, "20250309T073000Z"), Err(Error::MissingTime));
    let one = |choice| zoned(posix, "30 1 * * *", ny, overlap(choice));
    chain(
        &one(Overlap::Both),
        "20251102T120000Z",
        &["20251102T063000Z", "20251102T053000Z"],
    );
    chain(
        &one(Overlap::Earlier),
        "20251102T120000Z",
        &["20251102T053000Z"],
    );
    chain(
        &one(Overlap::Later),
        "20251102T063000Z",
        &["20251101T053000Z"],
    );
    // The lower label 02:15 has the later instant.
    let plan = zoned(posix, "15,30 2 * * *", lord_howe, gap(Gap::ShiftForward));
    chain(
        &plan,
        "20251004T160000Z",
        &["20251004T154500Z", "20251004T153000Z"],
    );
}

#[test]
fn previous_examples_in_caller_tables() {
    zoned_examples(&new_york_2025(), &lord_howe_2025());
}

#[cfg(feature = "iana")]
fn iana(name: &str) -> Zone {
    crate::recurrence::IanaZone::load(name).unwrap().as_zone()
}

#[cfg(feature = "iana")]
#[test]
fn previous_examples_in_iana_zones() {
    zoned_examples(&iana("America/New_York"), &iana("Australia/Lord_Howe"));
}

/// "Repeated and skipped times": the Lord Howe labels 02:15 and 02:30 of
/// 5 October, 15:45Z and 15:30Z, from cursors where the change is and is not
/// among the days around the cursor.
#[cfg(feature = "iana")]
#[test]
fn previous_long_after_a_change() {
    let text = "15,30 2 5 10 *";
    let zone = iana("Australia/Lord_Howe");
    let plan = zoned(Dialect::Posix2017, text, &zone, gap(Gap::ShiftForward));
    for day in 5..=20 {
        let cursor = format!("202510{day:02}T000000Z");
        chain(&plan, &cursor, &["20251004T154500Z", "20251004T153000Z"]);
    }
}

/// docs/cron.md, `Dialect::Vixie`: a fixed job runs at a gap and in the first
/// pass of an overlap. A wildcard job skips a gap and runs in both passes.
fn vixie_default_in_new_york(ny: &Zone) {
    let vixie = |text| zoned(Dialect::Vixie, text, ny, None);
    chain(
        &vixie("30 2 * * *"),
        "20250309T120000Z",
        &["20250309T070000Z", "20250308T073000Z"],
    );
    chain(
        &vixie("30 1 * * *"),
        "20251102T120000Z",
        &["20251102T053000Z", "20251101T053000Z"],
    );
    // 03:30 EDT, then 01:30 and 00:30 EST.
    chain(
        &vixie("30 * * * *"),
        "20250309T080000Z",
        &["20250309T073000Z", "20250309T063000Z", "20250309T053000Z"],
    );
    // 01:30 EST, then 01:30 and 00:30 EDT.
    chain(
        &vixie("30 * * * *"),
        "20251102T070000Z",
        &["20251102T063000Z", "20251102T053000Z", "20251102T043000Z"],
    );
    // Labels and instants interleave: 01:00 and 01:30 each occur twice.
    chain(
        &vixie("*/30 1 * * *"),
        "20251102T120000Z",
        &[
            "20251102T063000Z",
            "20251102T060000Z",
            "20251102T053000Z",
            "20251102T050000Z",
            "20251101T053000Z",
        ],
    );
}

#[test]
fn previous_with_the_vixie_default() {
    vixie_default_in_new_york(&new_york_2025());
    #[cfg(feature = "iana")]
    vixie_default_in_new_york(&iana("America/New_York"));
}

/// "Errors": a change of exactly three hours backward is `Unsupported`. At
/// 12:00Z the clock goes back from 12:00 to 09:00, so the label 10:30 has
/// e = 10:30Z and l = 13:30Z.
#[test]
fn previous_with_three_hours_backward() {
    let undefined = Err(Error::Unsupported(Reason::CronBackwardChange));
    let zone = zone_of(&[change("20250101T120000Z", -10_800)]);
    for text in ["30 10 * * *", "*/30 10 * * *"] {
        let plan = zoned(Dialect::Vixie, text, &zone, None);
        assert_eq!(before(&plan, "20250101T130000Z"), undefined, "{text}");
    }
    let plan = zoned(Dialect::Vixie, "30 10 * * *", &zone, None);
    // e < t starts one second after e.
    assert_eq!(
        before(&plan, "20250101T103000Z"),
        at_text("20241231T103000Z")
    );
    assert_eq!(before(&plan, "20250101T103001Z"), undefined);
    // The next day 10:30 is 13:30Z. Until it is before t it is not r.
    assert_eq!(before(&plan, "20250102T133000Z"), undefined);
    assert_eq!(
        before(&plan, "20250102T133001Z"),
        at_text("20250102T133000Z")
    );
    // 12:30 is 15:30Z, above l.
    let plan = zoned(Dialect::Vixie, "30 10,12 * * *", &zone, None);
    assert_eq!(before(&plan, "20250101T153000Z"), undefined);
    assert_eq!(
        before(&plan, "20250101T153001Z"),
        at_text("20250101T153000Z")
    );
    // Four hours backward, to 08:00: every job uses both passes.
    let zone = zone_of(&[change("20250101T120000Z", -14_400)]);
    let plan = zoned(Dialect::Vixie, "30 10 * * *", &zone, None);
    chain(
        &plan,
        "20250102T000000Z",
        &["20250101T143000Z", "20250101T103000Z", "20241231T103000Z"],
    );
    // A caller policy replaces the rule: 10:30 at the new offset.
    let zone = zone_of(&[change("20250101T120000Z", -10_800)]);
    let plan = zoned(
        Dialect::Vixie,
        "30 10 * * *",
        &zone,
        overlap(Overlap::Later),
    );
    chain(&plan, "20250102T000000Z", &["20250101T133000Z"]);
}

/// "Errors": e < t and l > r. In New York 02:30 on 9 March has e = 06:30Z
/// and l = 07:30Z, and 03:30 is 07:30Z too.
#[test]
fn previous_error_rule_at_its_edges() {
    let ny = new_york_2025();
    let missing = Err(Error::MissingTime);
    let plan = |text| zoned(Dialect::Posix2017, text, &ny, gap(Gap::Error));
    let two = plan("30 2 * * *");
    assert_eq!(before(&two, "20250309T063001Z"), missing);
    // 10 March 02:30 EDT is 06:30Z.
    assert_eq!(before(&two, "20250310T063000Z"), missing);
    assert_eq!(
        before(&two, "20250310T063001Z"),
        at_text("20250310T063000Z")
    );
    // l = r does not fail.
    let both = plan("30 2,3 * * *");
    assert_eq!(before(&both, "20250309T073000Z"), missing);
    assert_eq!(
        before(&both, "20250309T073001Z"),
        at_text("20250309T073000Z")
    );
    // The same where an older offset, ten hours west, widens the search.
    let west = [
        change("20250201T000000Z", -18_000),
        change("20250309T070000Z", -14_400),
    ];
    let west = Zone::new("Test/Zone", "1", -36_000, &west).unwrap();
    let policy = gap(Gap::Error);
    let plan_west = zoned(Dialect::Posix2017, "30 2,3 * * *", &west, policy);
    assert_eq!(before(&plan_west, "20250309T073000Z"), missing);
    assert_eq!(
        before(&plan_west, "20250309T073001Z"),
        at_text("20250309T073000Z")
    );
    // r = 07:29Z is below l, even when no instant lies between r and t.
    let minutes = plan("29,30 2,3 * * *");
    for cursor in ["20250309T073000Z", "20250309T072901Z"] {
        assert_eq!(before(&minutes, cursor), missing, "{cursor}");
    }
    // The greatest qualifying label gives the error. 12:30 is missing on
    // 1 January and repeated on 3 January (11:30Z and 12:30Z).
    let zone = zone_of(&[
        change("20250101T120000Z", 3600),
        change("20250103T120000Z", 0),
    ]);
    let policy = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let plan = zoned(Dialect::Posix2017, "30 12 1,3 1 *", &zone, Some(policy));
    assert_eq!(before(&plan, "20250104T000000Z"), Err(Error::RepeatedTime));
    assert_eq!(before(&plan, "20250103T113000Z"), missing);
    assert_eq!(
        before(&plan, "20250101T113000Z"),
        at_text("20240103T123000Z")
    );
}

/// "Errors": `OutOfRange` under the same condition, at both ends of the era.
#[test]
fn previous_civil_range_errors() {
    // The clock goes back from 01:00 to 00:00 at the first instant, so 00:30
    // is 30 minutes before year 1 and 0001-01-01T00:30Z.
    let zone = Zone::new("Test/Zone", "1", 3600, &[change("00010101T000000Z", 0)]).unwrap();
    let first = |choice| {
        let plan = zoned(
            Dialect::Posix2017,
            "30 0 1 1 *",
            &zone,
            Some(Policy {
                overlap: choice,
                ..PRE_TRANSITION
            }),
        );
        before(&plan, "00010101T120000Z")
    };
    // 00:30Z is not r, or l = r would hide the error.
    assert_eq!(first(Overlap::Both), Err(Error::OutOfRange));
    assert_eq!(first(Overlap::Earlier), Err(Error::OutOfRange));
    assert_eq!(first(Overlap::Error), Err(Error::RepeatedTime));
    assert_eq!(first(Overlap::Later), at_text("00010101T003000Z"));
    assert_eq!(first(Overlap::Skip), NONE);
    // The clock goes back from 23:30 to 22:30, so 23:15 is 23:15Z and 00:15Z
    // of year 10000.
    let zone = zone_of(&[change("99991231T233000Z", -3600)]);
    let last = |choice| zoned(Dialect::Posix2017, "15 23 31 12 *", &zone, overlap(choice));
    let end = "99991231T235959Z";
    assert_eq!(before(&last(Overlap::Both), end), Err(Error::OutOfRange));
    chain(
        &last(Overlap::Both),
        "99991231T231500Z",
        &["99981231T231500Z"],
    );
    chain(&last(Overlap::Earlier), end, &["99991231T231500Z"]);
}

/// "Errors": no label fails at the first instant, whatever its projections.
/// Offsets change there by an hour, so 00:30 has one projection 30 minutes
/// before year 1 and one at 00:30Z.
#[test]
fn previous_at_the_first_instant_never_fails() {
    let strict = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let shifts = Policy {
        gap: Gap::ShiftBackward,
        overlap: Overlap::Both,
        ..PRE_TRANSITION
    };
    for (old, new, error) in [
        (0, 3600, Error::MissingTime),
        (3600, 0, Error::RepeatedTime),
    ] {
        let changes = [change("00010101T000000Z", new)];
        let zone = Zone::new("Test/Zone", "1", old, &changes).unwrap();
        for (policy, error) in [(strict, error), (shifts, Error::OutOfRange)] {
            let plan = zoned(Dialect::Posix2017, "30 0 1 1 *", &zone, Some(policy));
            let first = at("00010101T000000Z");
            assert_eq!(plan.previous(first, 0).unwrap(), Next::Exhausted);
            assert_eq!(before(&plan, "00010101T000001Z"), Err(error));
        }
    }
}

/// "Errors": only the instant is checked, not its local reading. The clock
/// jumps from 30 minutes before year 1 to 00:30 at 01:30Z, two hours and then
/// one hour behind. Backward, the label 00:15 is 01:15Z, which reads 45
/// minutes before year 1.
#[test]
fn previous_ignores_the_reading_of_a_shifted_time() {
    let changes = [change("00010101T013000Z", -3600)];
    let zone = Zone::new("Test/Zone", "1", -7200, &changes).unwrap();
    let policy = gap(Gap::ShiftBackward);
    let plan = zoned(Dialect::Posix2017, "15 0 1 1 *", &zone, policy);
    chain(&plan, "00010101T120000Z", &["00010101T011500Z"]);
}

/// "Outcomes": the edges of years 0001 through 9999.
#[test]
fn previous_at_the_edges_of_the_era() {
    let every = utc(Dialect::Vixie, "* * * * *");
    assert_eq!(before(&every, "00010101T000000Z"), NONE);
    chain(&every, "00010101T000001Z", &["00010101T000000Z"]);
    chain(
        &every,
        "99991231T235959Z",
        &["99991231T235900Z", "99991231T235800Z"],
    );
    // The last label is 23:59, at 14:59Z nine hours east. Nine hours west,
    // the first label is 00:00, at 09:00Z.
    let fixed = |offset| Zone::new("Test/Zone", "1", offset, &[]).unwrap();
    let east = zoned(Dialect::Vixie, "* * * * *", &fixed(32_400), None);
    chain(&east, "99991231T235959Z", &["99991231T145900Z"]);
    let west = zoned(Dialect::Vixie, "* * * * *", &fixed(-32_400), None);
    chain(&west, "00010101T090001Z", &["00010101T090000Z"]);
    assert_eq!(before(&west, "00010101T090000Z"), NONE);
    // The widest offsets of a caller table.
    for offset in [86_399, -86_399] {
        let plan = zoned(Dialect::Vixie, "* * * * *", &fixed(offset), None);
        for cursor in ["00010101T000000Z", "99991231T235959Z"] {
            assert!(before(&plan, cursor).is_ok(), "{offset} {cursor}");
        }
    }
    // An expression without any date is Exhausted, never KnownEmpty.
    let never = utc(Dialect::Vixie, "0 0 31 2 *");
    for cursor in ["00010101T000000Z", "20250101T000000Z", "99991231T235959Z"] {
        assert_eq!(before(&never, cursor), NONE);
    }
}

#[cfg(feature = "iana")]
#[test]
fn previous_at_the_edges_of_the_era_in_iana_zones() {
    // Local mean time in New York was 4:56:02 behind UTC.
    let ny = iana("America/New_York");
    let plan = zoned(Dialect::Posix2017, "0 0 1 1 *", &ny, None);
    chain(&plan, "00010101T045603Z", &["00010101T045602Z"]);
    for cursor in ["00010101T000000Z", "00010101T045602Z"] {
        assert_eq!(before(&plan, cursor), NONE);
    }
    let plan = zoned(Dialect::Posix2017, "0 * * * *", &ny, None);
    chain(&plan, "99991231T235959Z", &["99991231T230000Z"]);
    let tokyo = zoned(Dialect::Posix2017, "* * * * *", &iana("Asia/Tokyo"), None);
    chain(&tokyo, "99991231T235959Z", &["99991231T145900Z"]);
}

/// "Outcomes" and "Shared model": Quartz and EventBridge cover 1970 through
/// 2199, by local label.
#[test]
fn previous_with_restricted_years() {
    for (dialect, text) in [
        (Dialect::Quartz, "0 0 0 1 1 ?"),
        (Dialect::EventBridge, "cron(0 0 1 1 ? *)"),
    ] {
        let plan = utc(dialect, text);
        for cursor in ["99991231T235959Z", "22000101T000000Z", "21990101T000001Z"] {
            assert_eq!(before(&plan, cursor), at_text("21990101T000000Z"));
        }
        chain(&plan, "19700101T000001Z", &["19700101T000000Z"]);
        for cursor in ["19700101T000000Z", "19690615T000000Z", "00010101T000000Z"] {
            assert_eq!(before(&plan, cursor), NONE);
        }
    }
    // 2030, 2080, 2130 and 2180.
    let plan = utc(Dialect::Quartz, "0 0 0 1 1 ? 2030/50");
    chain(
        &plan,
        "25000101T000000Z",
        &[
            "21800101T000000Z",
            "21300101T000000Z",
            "20800101T000000Z",
            "20300101T000000Z",
        ],
    );
    assert_eq!(before(&plan, "20300101T000000Z"), NONE);
    // Nine hours east the first label of 1970 is an instant of 1969.
    let zone = Zone::new("Test/Zone", "1", 32_400, &[]).unwrap();
    let plan = zoned(Dialect::Quartz, "0 0 0 1 1 ?", &zone, None);
    chain(&plan, "19691231T150001Z", &["19691231T150000Z"]);
    assert_eq!(before(&plan, "19691231T150000Z"), NONE);
}

/// `Dialect::Temporal`: conjoined day fields, a year field and a zone prefix.
#[test]
fn previous_with_temporal_strings() {
    // Friday the 13th: September and December 2024, then June 2025.
    let plan = utc(Dialect::Temporal, "0 0 13 * fri");
    chain(
        &plan,
        "20250613T000000Z",
        &["20241213T000000Z", "20240913T000000Z"],
    );
    let plan = utc(Dialect::Temporal, "15 0 12 1 6 * 2050");
    chain(&plan, "99990101T000000Z", &["20500601T120015Z"]);
    assert_eq!(before(&plan, "20500601T120015Z"), NONE);
    let ny = new_york_2025();
    let text = "CRON_TZ=America/New_York 30 2 * * *";
    let plan = zoned(Dialect::Temporal, text, &ny, None);
    chain(&plan, "20250309T120000Z", &["20250308T073000Z"]);
}

/// `Dialect::Quartz`, the special day forms.
#[test]
fn previous_with_quartz_day_forms() {
    for (days, cursor, want) in [
        // 2025-08-31 is a Sunday.
        ("LW * ?", "20250901T000000Z", "20250829T120000Z"),
        // 1 March and 1 February 2025 are Saturdays.
        ("1W * ?", "20250315T000000Z", "20250303T120000Z"),
        ("1W * ?", "20250303T120000Z", "20250203T120000Z"),
        // 2025-02-15 is a Saturday.
        ("15W * ?", "20250220T000000Z", "20250214T120000Z"),
        // 2027-02-28 is a Sunday and the last day.
        ("28W * ?", "20270301T000000Z", "20270226T120000Z"),
        ("L * ?", "20240301T000000Z", "20240229T120000Z"),
        ("L-3 * ?", "20250301T000000Z", "20250225T120000Z"),
        ("? * 2L", "20250127T120000Z", "20241230T120000Z"),
        // The third Friday of December 2024.
        ("? * 6#3", "20250117T120000Z", "20241220T120000Z"),
        // January and February 2025 have four Mondays.
        ("? * 2#5", "20250301T000000Z", "20241230T120000Z"),
        // 29 February is a Thursday every 28 years.
        ("? 2 5#5", "20520229T120000Z", "20240229T120000Z"),
    ] {
        let plan = utc(Dialect::Quartz, &format!("0 0 12 {days}"));
        assert_eq!(before(&plan, cursor), at_text(want), "{days}");
    }
}

/// `Dialect::Posix2017`, day rule: a weekday matches outside the months.
#[test]
fn previous_with_day_unions() {
    // 1 February 2025 is a Saturday. Mondays: 27 January, 30 December.
    let posix = utc(Dialect::Posix2017, "0 0 1 2 1");
    chain(
        &posix,
        "20250202T000000Z",
        &["20250201T000000Z", "20250127T000000Z", "20250120T000000Z"],
    );
    chain(&posix, "20250106T000000Z", &["20241230T000000Z"]);
    // Vixie keeps the month: Monday 26 February 2024.
    let vixie = utc(Dialect::Vixie, "0 0 1 2 1");
    chain(
        &vixie,
        "20250202T000000Z",
        &["20250201T000000Z", "20240226T000000Z"],
    );
}

/// "Work": the units of each case, counted by hand.
#[test]
fn previous_budget_thresholds() {
    for (dialect, text, cursor, want, units) in [
        // May, April, then 31 March and its clock.
        (
            Dialect::Vixie,
            "0 0 31 3 *",
            "20250502T000000Z",
            Some("20250331T000000Z"),
            4,
        ),
        // 2 January and its clock, then 1 January and its clock.
        (
            Dialect::Vixie,
            "0 12 * * *",
            "20250102T120000Z",
            Some("20250101T120000Z"),
            4,
        ),
        // POSIX skips no months: 1 May, then Wednesday 30 April and its clock.
        (
            Dialect::Posix2017,
            "0 0 31 3 3",
            "20250502T000000Z",
            Some("20250430T000000Z"),
            3,
        ),
        // Part of 2025, 2024 and 2023, then 31 December 2022 and its clock.
        (
            Dialect::Quartz,
            "0 0 0 31 12 ? 2022",
            "20250615T000000Z",
            Some("20221231T000000Z"),
            5,
        ),
        // The years 1 through 2026.
        (
            Dialect::Quartz,
            "0 0 0 1 1 ? 2027",
            "20260615T000000Z",
            None,
            2026,
        ),
        // The 400 years 2001 through 2400: 11 months in each, and the days
        // of February, 400 * 28 + 97.
        (
            Dialect::Vixie,
            "0 0 30 2 *",
            "24010101T000000Z",
            None,
            4400 + 11_297,
        ),
        // Nothing precedes the first instant, so nothing is inspected.
        (Dialect::Vixie, "* * * * *", "00010101T000000Z", None, 0),
    ] {
        let plan = utc(dialect, text);
        let want = want.map_or(Next::Exhausted, |t| Next::At(at(t)));
        assert_eq!(plan.previous(at(cursor), units).unwrap(), want, "{text}");
        if units > 0 {
            assert_eq!(
                plan.previous(at(cursor), units - 1),
                Err(Error::BudgetExceeded),
                "{text}"
            );
        }
    }
}

/// "Work": just after local midnight one day and its clock are enough, as
/// for `next` just before it.
#[cfg(feature = "iana")]
#[test]
fn previous_near_midnight_costs_as_much_as_next() {
    let plan = zoned(Dialect::Vixie, "0 0 * * *", &iana("America/New_York"), None);
    let midnight = Next::At(at("20250106T050000Z"));
    assert_eq!(plan.previous(at("20250106T050001Z"), 2).unwrap(), midnight);
    assert_eq!(plan.next(at("20250106T045959Z"), 2).unwrap(), midnight);
    assert_eq!(
        plan.previous(at("20250106T050001Z"), 1),
        Err(Error::BudgetExceeded)
    );
}

/// A fixed sequence for the properties below.
fn random(state: &mut u64) -> i64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as i64
}

/// The backward field search is a downward scan through `Fields::matches`.
#[test]
fn backward_search_matches_scan() {
    let cases = [
        (Dialect::Vixie, "*/7 3-5 13 * fri", 60),
        (Dialect::Vixie, "0 0 */2 * 6", 60),
        (Dialect::Kubernetes, "15 */5 */3 * 1-2", 60),
        (Dialect::Posix2017, "0 12 1,31 1,3 0", 60),
        (Dialect::Quartz, "0 */20 1 LW * ?", 60),
        (Dialect::Quartz, "0 0 0 L-2 * ?", 60),
        (Dialect::EventBridge, "cron(10 22-2 1W * ? 2024-2025)", 60),
        (Dialect::Quartz, "7/13 8,59 */6 ? * 2#1", 1),
        (Dialect::Quartz, "30 0 * ? * *", 1),
    ];
    let mut state = 1;
    for (dialect, text, step) in cases {
        let cron = Cron::parse(dialect, text).unwrap();
        for start in ["20240305T000000Z", "20260110T120000Z", "20250601T000000Z"] {
            for _ in 0..4 {
                let below = at(start).0 - random(&mut state) % (3 * DAY);
                let floor = below - random(&mut state) % (if step == 1 { 2 } else { 21 } * DAY);
                let top = (below - 1).div_euclid(step) * step;
                let scan = (0..)
                    .map(|i| top - i * step)
                    .take_while(|&t| t >= floor)
                    .find(|&t| cron.fields.matches(t));
                let mut work = 1_000_000;
                let found = cron.fields.search_back(floor, below, &mut work);
                assert_eq!(found.unwrap(), scan, "{text} in {floor}..{below}");
            }
        }
    }
}

/// The definition in "Errors", over every label whose instants can fall
/// within `span` before `t`: r first, then the greatest label that fails.
/// None when that span does not settle r.
fn by_definition(plan: &CronPlan, t: i64, span: i64) -> Option<Result<Next, Error>> {
    let labels = plan.labels();
    let mut r = None;
    let mut rejected = Vec::new();
    let first = (t - span).div_euclid(60) * 60;
    for label in (first..t + DAY)
        .step_by(60)
        .filter(|&l| plan.fields.matches(l))
    {
        let mapping = plan.zone.as_ref().unwrap().mapping(label).unwrap();
        let (e, l) = match mapping {
            Mapping::Unique(t) => (t, t),
            Mapping::Gap {
                backward, forward, ..
            } => (backward, forward),
            Mapping::Overlap { earlier, later } => (earlier, later),
        };
        let (policy, undefined) = labels.policy(mapping);
        use super::super::resolution::{Error as Rejected, Hits};
        let hits = match policy.resolve(mapping) {
            core::result::Result::Ok(Hits::Skipped) => [None, None],
            core::result::Result::Ok(Hits::One(a)) => [Some(a), None],
            core::result::Result::Ok(Hits::Two(a, b)) => [Some(a), Some(b)],
            Err(why) => {
                let error = match why {
                    Rejected::MissingTime => Error::MissingTime,
                    _ if undefined => Error::Unsupported(Reason::CronBackwardChange),
                    _ => Error::RepeatedTime,
                };
                rejected.push((e, l, error));
                continue;
            }
        };
        r = r.max(hits.into_iter().flatten().filter(|&h| h < t).max());
    }
    // Labels below the span have instants before `t - span + DAY`.
    let r = r.filter(|&r| r >= t - span + DAY)?;
    let failure = rejected
        .into_iter()
        .rev()
        .find(|&(e, l, _)| e < t && l > r)
        .map(|(_, _, error)| error);
    Some(failure.map_or(core::result::Result::Ok(Next::At(Instant(r))), Err))
}

const POLICIES: [(Gap, Overlap); 8] = [
    (Gap::Skip, Overlap::Both),
    (Gap::ShiftForward, Overlap::Earlier),
    (Gap::ShiftBackward, Overlap::Later),
    (Gap::Transition, Overlap::Skip),
    (Gap::Error, Overlap::Both),
    (Gap::ShiftForward, Overlap::Error),
    (Gap::Transition, Overlap::Error),
    (Gap::Error, Overlap::Error),
];

/// Every policy and the Vixie default, at random cursors near `centre`.
/// Returns how many answers were instants and errors.
fn check_definition(zone: &Zone, centre: i64, state: &mut u64) -> [usize; 2] {
    let mut seen = [0, 0];
    let policies = POLICIES.iter().map(|&(gap, overlap)| {
        Some(Policy {
            gap,
            overlap,
            ..PRE_TRANSITION
        })
    });
    for policy in policies.chain([None]) {
        for text in ["30 2 * * *", "*/20 0,9-11,23 * * *", "7 */5 */2 * *"] {
            let plan = zoned(Dialect::Vixie, text, zone, policy);
            // Half of the cursors are next to an occurrence.
            let mut t = centre + random(state) % (6 * DAY) - 3 * DAY;
            if random(state) % 2 == 0 {
                if let core::result::Result::Ok(Next::At(near)) = plan.next(Instant(t), WORK) {
                    t = near.0 + random(state) % 2;
                }
            }
            let Some(want) = by_definition(&plan, t, 5 * DAY) else {
                continue;
            };
            let found = plan.previous(Instant(t), WORK);
            assert_eq!(found, want, "{text} {policy:?} before {}", Instant(t));
            seen[usize::from(found.is_err())] += 1;
            round_trips(&plan, t);
        }
    }
    seen
}

/// "Round trips", when neither query fails.
fn round_trips(plan: &CronPlan, t: i64) {
    use core::result::Result::Ok;
    let t = Instant(t);
    let (Ok(before), Ok(after), Ok(hit)) = (
        plan.previous(t, WORK),
        plan.next(t, WORK),
        plan.matches(t, WORK),
    ) else {
        return;
    };
    let here = Next::At(t);
    if let Next::At(p) = before {
        if let Ok(back) = plan.next(p, WORK) {
            assert_eq!(&back, if hit { &here } else { &after }, "after {p}");
        }
    }
    if let Next::At(n) = after {
        if let Ok(back) = plan.previous(n, WORK) {
            assert_eq!(&back, if hit { &here } else { &before }, "before {n}");
        }
    }
    let limits = Limits {
        items: 1000,
        work: WORK,
    };
    if let Ok(page) = plan.between(Instant(t.0 - 2 * DAY)..t, limits) {
        assert!(page.more.is_none());
        match (page.items.last(), &before) {
            (Some(&last), found) => assert_eq!(found, &Next::At(last)),
            (None, Next::At(p)) => assert!(p.0 < t.0 - 2 * DAY),
            (None, _) => {}
        }
    }
}

/// "Previous occurrence" against its definition, in tables with offsets up to
/// a day either way and changes as little as 48 hours apart.
#[test]
fn previous_matches_its_definition_in_caller_tables() {
    let mut state = 7;
    let mut seen = [0, 0];
    let middle = at("20250601T000000Z").0;
    for round in 0..60 {
        let mut offset = |narrow: bool| {
            let bound = if narrow { 4 * 3600 } else { DAY - 60 };
            ((random(&mut state) % (2 * bound + 1) - bound) / 60 * 60) as i32
        };
        let narrow = round % 3 == 0;
        let initial = offset(narrow);
        let mut when = middle - 2 * DAY;
        let mut changes = Vec::new();
        for _ in 0..3 {
            let to = offset(narrow);
            changes.push(Transition {
                at: Instant(when),
                offset: to,
            });
            when += 2 * DAY + i64::from(offset(true).max(0));
        }
        if narrow {
            // The change that the Vixie default leaves undefined.
            changes[1].offset = changes[0].offset - 10_800;
        }
        let zone = Zone::new("Test/Zone", "1", initial, &changes).unwrap();
        let found = check_definition(&zone, middle, &mut state);
        seen = [seen[0] + found[0], seen[1] + found[1]];
    }
    assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
}

/// The same around changes of bundled zones, where the fast path applies.
#[cfg(feature = "iana")]
#[test]
fn previous_matches_its_definition_in_iana_zones() {
    let mut state = 11;
    for (name, change) in [
        ("America/New_York", "20250309T070000Z"),
        ("America/New_York", "20251102T060000Z"),
        ("Australia/Lord_Howe", "20251004T153000Z"),
        ("Antarctica/Troll", "20250330T010000Z"),
        // A whole day skipped.
        ("Pacific/Apia", "20111230T100000Z"),
        // No change nearby.
        ("Asia/Tokyo", "20250601T000000Z"),
    ] {
        for days in [0, 2, 5] {
            check_definition(&iana(name), at(change).0 + days * DAY, &mut state);
        }
    }
}

/// Queries near wide changes, in a zone that has a neighborhood and in a table
/// with the same changes, which has none. The changes are as wide and as close
/// as `Zone::new` allows, which no bundled zone has. So a search meets a second
/// change after the one in its neighborhood, and gaps of up to two days. Half of
/// the windows start four to seven days before a change and end up to a day
/// after the first projection of a label that it leaves out.
#[cfg(feature = "iana")]
#[test]
fn wide_changes_match_a_table() {
    const HOUR: i64 = 3600;
    let mut state = 23;
    // Windows whose answer needs a label past the bound by the offsets in
    // force, without and with a change in the neighborhood.
    let mut needed = [0, 0];
    let middle = at("20250601T000000Z").0;
    for round in 0..150 {
        let mut offset = |sign: i64| {
            let size = [DAY - 1, 12 * HOUR, 14 * HOUR, random(&mut state) % DAY];
            (sign * size[(random(&mut state) % 4) as usize]) as i32
        };
        // The wide gap is the first change or, after a small one, the second.
        let initial = offset(-1);
        let second = if round % 2 == 0 { 1 } else { -1 };
        let offsets = [offset(second), offset(-second), offset(second)];
        let gap = (round % 2) as usize;
        let width = i64::from(offsets[gap] - if gap == 0 { initial } else { offsets[0] });
        let mut when = middle;
        let changes = offsets.map(|offset| {
            when += 2 * DAY + random(&mut state) % (5 * DAY);
            Transition {
                at: Instant(when),
                offset,
            }
        });
        let table = Zone::new("Test", "1", initial, &changes).unwrap();
        let read = crate::recurrence::IanaZone::of_changes(initial, &changes).as_zone();
        for policy in POLICIES {
            let policy = Some(Policy {
                gap: policy.0,
                overlap: policy.1,
                ..PRE_TRANSITION
            });
            for text in ["30 2 * * *", "0 */5 */2 * *"] {
                let plans = [&read, &table].map(|z| zoned(Dialect::Vixie, text, z, policy));
                let (lo, hi) = if random(&mut state) % 2 == 0 {
                    let to = changes[(random(&mut state) % 3) as usize].at.0;
                    let lo = to - 2 * DAY - random(&mut state) % (5 * DAY);
                    (lo, lo + 1 + random(&mut state) % (6 * DAY))
                } else {
                    let to = changes[gap].at.0;
                    let lo = to - 4 * DAY - random(&mut state) % (3 * DAY);
                    let hi = to - width + random(&mut state) % DAY;
                    (lo, hi.max(lo + 1))
                };
                let case = format!("{text} {policy:?} {lo}..{hi} {initial} {changes:?}");
                let window = Instant(lo)..Instant(hi);
                for items in [2, 1000] {
                    let limits = Limits { items, work: WORK };
                    let pages = plans.each_ref().map(|p| p.between(window.clone(), limits));
                    assert_eq!(pages[0], pages[1], "{case}");
                    let long = plans.each_ref().map(|p| {
                        let long = p.clone().lasting(Length::nominal(2, 0)).unwrap();
                        long.overlapping(window.clone(), limits)
                    });
                    // The lower bound depends on the least and greatest offset
                    // in the years 1 to 9999, which are the same here.
                    assert_eq!(long[0], long[1], "{case}");
                }
                let first = plans
                    .each_ref()
                    .map(|p| p.first_in_window(window.clone(), WORK));
                assert_eq!(first[0], first[1], "{case}");
                let next = plans.each_ref().map(|p| p.next(window.start, WORK));
                assert_eq!(next[0], next[1], "{case}");
                let last = plans.each_ref().map(|p| p.previous(window.end, WORK));
                assert_eq!(last[0], last[1], "{case}");
                // Whether the bound without the later gap would be too low.
                let near = plans[0].labels().near(lo);
                let (_, max, covered) = local_bounds(&near, (-DAY, DAY));
                if hi + max < covered && hi > plans[0].labels().first_gap_after(covered) {
                    let one = matches!(near, Some((_, Neighborhood::Change(_))));
                    needed[usize::from(one)] += 1;
                }
            }
        }
    }
    assert!(needed[0] > 20 && needed[1] > 20, "{needed:?}");
}

/// The proof at `Labels::last_before` needs changes of offset at least 48
/// hours apart. `Zone::new` enforces that for tables, and this checks the
/// bundled zones.
#[cfg(feature = "iana")]
#[test]
fn bundled_changes_are_two_days_apart() {
    let from = jiff::Timestamp::from_second(-6_000_000_000).unwrap();
    // The annual rules in force in 2100 repeat after it.
    let to = jiff::Timestamp::from_second(at("21000101T000000Z").unix_seconds()).unwrap();
    let mut close = Vec::new();
    for name in jiff_tzdb::available() {
        let (_, data) = jiff_tzdb::get(name).unwrap();
        let zone = jiff::tz::TimeZone::tzif(name, data).unwrap();
        let mut offset = zone.to_offset(from);
        let mut last = i64::MIN / 2;
        for t in zone.following(from).take_while(|t| t.timestamp() < to) {
            if t.offset() == offset {
                continue;
            }
            offset = t.offset();
            let now = t.timestamp().as_second();
            if now - last < 2 * DAY {
                close.push((name, now - last, now));
            }
            last = now;
        }
    }
    assert_eq!(close, []);
}

/// Zones with one change at `at`, read from a bundled zone and from a table. The
/// table has no neighborhood.
#[cfg(feature = "iana")]
fn both_forms(name: &str, before: i32, at: Instant, offset: i32) -> [Zone; 2] {
    let table = Zone::new(name, "1", before, &[Transition { at, offset }]).unwrap();
    [iana(name), table]
}

/// A query looks at a label or two that do not matter, not at all of those
/// between the offsets on the two sides of a change. An expression that matches
/// every second has 86,400 of them where Apia left out a day.
#[cfg(feature = "iana")]
#[test]
fn every_second_near_a_change_is_cheap() {
    let changes = [
        ("Pacific/Apia", -36_000, "20111230T100000Z", 50_400),
        ("Pacific/Kwajalein", -43_200, "19930821T120000Z", 43_200),
        ("Europe/London", 0, "20250330T010000Z", 3_600),
        ("Europe/London", 3_600, "20251026T010000Z", 0),
    ];
    for (name, before, change, offset) in changes {
        let change = at(change);
        for zone in both_forms(name, before, change, offset) {
            for (gap, overlap) in POLICIES {
                let policy = Policy {
                    gap,
                    overlap,
                    ..PRE_TRANSITION
                };
                let plan = zoned(Dialect::Temporal, "* * * * * * *", &zone, Some(policy));
                for hours in -100..100 {
                    let t = Instant(change.0 + hours * 3_600 + 1_234);
                    let ample = plan.matches(t, 1_000_000);
                    assert_eq!(plan.matches(t, 12), ample, "{name} {policy:?} {hours}");
                    let ample = plan.next(t, 1_000_000);
                    assert_eq!(plan.next(t, 12), ample, "{name} {policy:?} {hours}");
                    let ample = plan.previous(t, 1_000_000);
                    assert_eq!(plan.previous(t, 12), ample, "{name} {policy:?} {hours}");
                    // Two units for each label. Up to a second label for an
                    // instant that two of them give.
                    let window = t..Instant(t.0 + 3 * DAY);
                    let page = |work| plan.between(window.clone(), Limits { items: 16, work });
                    assert_eq!(page(80), page(1_000_000), "{name} {policy:?} {hours}");
                }
            }
        }
    }
}

/// The offsets around the cursor do not cover an answer years later. The search
/// still ends there, and does not go through another day of labels.
#[cfg(feature = "iana")]
#[test]
fn every_second_of_a_later_year_is_cheap() {
    let zone = iana("Europe/London");
    let after = at("20170102T230150Z");
    for (text, budget, first) in [
        // Years cost a unit each, and the first year is one of them.
        ("* * * * * * */3", 1 + 4, "20180101T000000Z"),
        ("* * * * * * 2091", 74 + 4, "20910101T000000Z"),
    ] {
        let plan = zoned(Dialect::Temporal, text, &zone, None);
        let core::result::Result::Ok(Next::At(found)) = plan.next(after, budget) else {
            panic!("{text}: {:?}", plan.next(after, budget));
        };
        assert_eq!(found, at(first));
        // Back from two years later.
        if text.ends_with("2091") {
            let last = plan.previous(at("20930601T000000Z"), 6);
            assert_eq!(
                last,
                core::result::Result::Ok(Next::At(at("20911231T235959Z")))
            );
        }
    }
}

/// What `Labels::skip` promises, against every
/// label in turn. The offsets are a few minutes, so that all of them can be
/// tried, and the changes are as close as a table allows.
#[test]
fn skipped_labels_are_not_needed() {
    let every = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let mut state = 11;
    let mut jumps = 0;
    let middle = at("20250601T000000Z").0;
    for _ in 0..400 {
        let mut offset = || (random(&mut state) % 401 - 200) as i32;
        let (initial, first, second) = (offset(), offset(), offset());
        let when = [middle, middle + 2 * DAY + random(&mut state) % 300];
        let changes = [(when[0], first), (when[1], second)].map(|(t, offset)| Transition {
            at: Instant(t),
            offset,
        });
        let zone = Zone::new("Test", "1", initial, &changes).unwrap();
        for (gap, overlap) in POLICIES {
            let policy = Policy {
                gap,
                overlap,
                ..PRE_TRANSITION
            };
            let labels = Labels::new(&every.fields, Some(&zone), policy, END);
            let lo = when[(random(&mut state) % 2) as usize] + random(&mut state) % 801 - 400;
            let window = lo..lo + 1 + random(&mut state) % 300;
            let needed = |label| match labels.resolve(&None, label, window.clone()) {
                Err(_) => true,
                core::result::Result::Ok(hits) => {
                    hits.into_iter().flatten().any(|t| window.contains(&t))
                }
            };
            // No label more than 200 seconds from the window can be needed.
            let (start, end) = (window.start - 210, window.end + 210);
            let from = start + random(&mut state) % (end - start);
            let case = format!("{policy:?} {initial} {changes:?} {window:?} {from}");
            let next = (from..end).find(|&label| needed(label));
            let found = labels.skip(from, &window, false);
            assert_eq!(found, next.unwrap_or(i64::MAX), "{case}");
            jumps += usize::from(found > from);
            let last = (start..from).rev().find(|&label| needed(label));
            let found = labels.skip(from, &window, true);
            assert_eq!(found, last.map_or(0, |label| label + 1), "{case}");
        }
    }
    assert!(jumps > 1_000, "{jumps}");
}

/// The same at the changes of the bundled zones, where the ranges of labels are
/// as wide as the change: the label at the end of a jump is needed, and a sample
/// of those before it is not.
#[cfg(feature = "iana")]
#[test]
fn skipped_labels_are_not_needed_in_iana_zones() {
    let every = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let mut state = 12;
    let mut jumps = 0;
    for name in jiff_tzdb::available() {
        let zone = iana(name);
        let start = at("18500101T000000Z").0 + random(&mut state) % (250 * 365 * DAY);
        let Some((change, before, after)) = zone.change_after(start) else {
            continue;
        };
        assert_eq!(
            zone.reading(change - 1),
            core::result::Result::Ok(change - 1 + before)
        );
        assert_eq!(
            zone.reading(change),
            core::result::Result::Ok(change + after)
        );
        for (gap, overlap) in POLICIES {
            let policy = Policy {
                gap,
                overlap,
                ..PRE_TRANSITION
            };
            let labels = Labels::new(&every.fields, Some(&zone), policy, END);
            let width = (after - before).abs() + 60;
            let lo = change + random(&mut state) % (3 * width) - 2 * width;
            let window = lo..lo + 1 + random(&mut state) % width;
            let from = lo + before.min(after) + random(&mut state) % (2 * width) - 60;
            let needed = |label| match labels.resolve(&None, label, window.clone()) {
                Err(_) => true,
                core::result::Result::Ok(hits) => {
                    hits.into_iter().flatten().any(|t| window.contains(&t))
                }
            };
            let case = format!("{name} {policy:?} {window:?} {from}");
            let found = labels.skip(from, &window, false);
            let end = found.min(window.end + DAY);
            assert!(found == i64::MAX || needed(found), "{case}: {found}");
            jumps += usize::from(found > from);
            for label in (from..end).step_by(997).chain(from.max(end - 3)..end) {
                assert!(!needed(label), "{case}: {label}");
            }
            let found = labels.skip(from, &window, true);
            let end = found.max(window.start - DAY);
            assert!(found == 0 || needed(found - 1), "{case}: {found}");
            for label in (end..from).step_by(997).chain(end..from.min(end + 3)) {
                assert!(!needed(label), "{case}: {label}");
            }
        }
    }
    assert!(jumps > 500, "{jumps}");
}

/// Near the ends of the era a label can have one instant in the window and the
/// other outside years 1 through 9999. It fails the query, so a search must not
/// pass over it, although the policy gives it no instant in the window.
#[test]
fn labels_with_an_instant_outside_the_era_are_not_skipped() {
    for change in [43_200, END - 43_200] {
        let changes = [Transition {
            at: Instant(change),
            offset: -36_000,
        }];
        let zone = Zone::new("Test", "1", 36_000, &changes).unwrap();
        let plan = zoned(Dialect::Vixie, "* * * * *", &zone, overlap(Overlap::Both));
        let t = Instant(change - 7_199);
        assert_eq!(plan.matches(t, WORK), Err(Error::OutOfRange), "{t}");
        let limits = Limits {
            items: 3,
            work: WORK,
        };
        let page = plan.between(t..Instant(t.0 + 50), limits);
        assert_eq!(page, Err(Error::OutOfRange), "{t}");
    }
}
