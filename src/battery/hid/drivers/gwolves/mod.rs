use super::{Feature, protocols};

pub(super) fn battery(channel: &Feature<'_>, pid: u16) -> Option<(&'static str, u8, bool)> {
    let (name, wired) = match pid {
        0x3808 | 0x3817 => ("G-Wolves HTM Plus", pid == 0x3808),
        0x6808 | 0x6817 => ("G-Wolves HSK Pro 2.0", pid == 0x6808),
        0x5608 | 0x5617 | 0x5618 | 0x5619 => ("G-Wolves HTXU", pid != 0x5617),
        0x3608 | 0x3617 | 0x3619 => ("G-Wolves Fenrir Pro", pid != 0x3617),
        0x3908 | 0x3917 => ("G-Wolves VUK", pid == 0x3908),
        0x7904 | 0x7913 => ("G-Wolves HT-S2", pid == 0x7904),
        0x3708 | 0x3717 => ("G-Wolves Fenrir Max", pid == 0x3708),
        0x5308 | 0x5317 => ("G-Wolves HTS Ultra", pid == 0x5308),
        0x7704 | 0x7713 => ("G-Wolves HTR", pid == 0x7704),
        0x3508 | 0x3517 => ("G-Wolves Fenrir", pid == 0x3508),
        0x7908 | 0x7917 => ("G-Wolves HT-S2 Pro", pid == 0x7908),
        0x5808 | 0x5817 => ("G-Wolves HSK Pro", pid == 0x5808),
        0x2708 | 0x2717 | 0x2719 => ("G-Wolves HTX Mini", pid != 0x2717),
        0x5408 | 0x5417 | 0x5418 | 0x5419 => ("G-Wolves HTS Plus", pid != 0x5417),
        0x5708 | 0x5717 => ("G-Wolves HTX", pid == 0x5708),
        0x5908 | 0x5917 => ("G-Wolves HSK Plus", pid == 0x5908),
        0x7204 | 0x7203 => ("G-Wolves HSK Lite", pid == 0x7204),
        0x7708 | 0x7717 => ("G-Wolves HTR Pro", pid == 0x7708),
        0x5804 | 0x5803 => ("G-Wolves HSK Pro ACE", pid == 0x5804),
        0x5404 | 0x5403 => ("G-Wolves HTS Plus ACE", pid == 0x5404),
        0x5704 | 0x5703 => ("G-Wolves HTX ACE", pid == 0x5704),
        0x5904 | 0x5903 => ("G-Wolves HSK Plus ACE", pid == 0x5904),
        0x4718 | 0x4719 => ("G-Wolves Lycan", true),
        0x4219 => ("G-Wolves WARG", true),
        0x5219 => ("G-Wolves HTS Plus Pro", true),
        0x3519 => ("G-Wolves Fenrir Asym", true),
        0x2619 => ("G-Wolves HTX Mini Asym", true),
        0x1619 => ("G-Wolves Fenrir Max Asym", true),
        0x2119 => ("G-Wolves VUK Mini", true),
        0x3854 => ("G-Wolves wireless mouse", false),
        _ => return None,
    };
    let (level, charging) = protocols::aurora(channel, wired)?;
    Some((name, level, charging))
}
