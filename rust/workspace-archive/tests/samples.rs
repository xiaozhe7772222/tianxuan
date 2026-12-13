use tianxuan_workspace_archive::samples::workspace_sample_v1;

#[test]
fn fixed_ids_and_only_their_exact_codes_match_the_manifest() {
    let mut actual = Vec::new();
    for line in include_str!("../evidence/samples.tsv").lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 7);
        let id = fields[0].parse::<u32>().unwrap();
        let code = workspace_sample_v1(id);
        assert_eq!(code, fields[6].parse::<i32>().unwrap());
        actual.push((id, code));
    }
    assert_eq!(actual, [(1, 101), (2, 102), (3, 103), (4, 104), (5, 105)]);
}

#[test]
fn unknown_ids_do_not_wrap_truncate_or_alias_valid_ids() {
    let rejected = |id| {
        if !(1..=5).contains(&id) {
            assert_eq!(workspace_sample_v1(id), -1);
        }
    };
    for id in 0..=u16::MAX as u32 {
        rejected(id);
    }
    for bit in 0..32 {
        for id in 0..=5 {
            rejected((1u32 << bit) | id);
            rejected(!((1u32 << bit) | id));
        }
    }
    for id in [
        u32::MAX,
        i32::MAX as u32,
        0x8000_0000,
        0xffff_0001,
        0x7fff_0005,
    ] {
        rejected(id);
    }
}

#[test]
fn interleaved_and_concurrent_calls_have_no_shared_sample_state() {
    let cases = [
        (1, 101),
        (2, 102),
        (4, 104),
        (u32::MAX, -1),
        (3, 103),
        (5, 105),
        (0, -1),
    ];
    std::thread::scope(|scope| {
        for offset in 0..cases.len() {
            scope.spawn(move || {
                for i in 0..(16 * cases.len()) {
                    let (id, expected) = cases[(offset + i) % cases.len()];
                    assert_eq!(workspace_sample_v1(id), expected);
                }
            });
        }
    });
}
