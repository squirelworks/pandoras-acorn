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
