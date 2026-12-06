from exporters.acornbundle.validate import Report, check_fold


def _run(fold):
    r = Report()
    check_fold({"fold": fold}, r)
    return r


def test_known_primitives_pass():
    r = _run({"profiles": {"strict": [], "macron_optional": ["strip_macron_breve"],
                           "loose": ["case(simple)", "strip_punct", "case(locale:tr)"]}})
    assert not r.errors and not r.warnings


def test_unknown_primitive_warns():
    r = _run({"profiles": {"strict": [], "loose": ["marks(all)", "case(odd)"]}})
    assert len(r.warnings) == 2 and not r.errors


def test_bad_shapes():
    assert _run({"profiles": []}).errors
    assert _run({"profiles": {"strict": "case"}}).errors
    assert any("strict" in w for w in _run({"profiles": {"loose": ["case"]}}).warnings)


def test_declared_tables_are_checked():
    ok = _run({"tone_marks": "\u0300\u0301", "explicit_map": {"đ": "d"}, "protect_letters": "йё",
               "profiles": {"strict": [], "t": ["strip_tone_marks"], "d": ["strip_all_diacritics", "explicit_map", "protect_letters"]}})
    assert not ok.errors and not ok.warnings
    r = _run({"profiles": {"strict": [], "t": ["strip_tone_marks"], "m": ["explicit_map"], "p": ["protect_letters"]}})
    assert len(r.warnings) == 3 and not r.errors
    assert _run({"explicit_map": ["đ"], "profiles": {"strict": []}}).errors
    assert _run({"tone_marks": 5, "profiles": {"strict": []}}).errors
