from endurance_sim.track import validate_track


def test_validates_gta_style_coordinate_objects():
    report = validate_track({"checkpoints": [{"x": 10, "y": -4, "z": 2}, {"x": 20, "y": 8, "z": 3}]})
    assert report.valid
    assert report.points == 2
    assert report.minimum == (10.0, -4.0, 2.0)
    assert report.maximum == (20.0, 8.0, 3.0)


def test_validates_coordinate_arrays():
    report = validate_track({"nodes": [[1, 2, 3], [4, 5, 6]]})
    assert report.valid
    assert report.points == 2


def test_reports_invalid_coordinate_objects():
    report = validate_track({"points": [{"x": "not-a-number", "y": 2}]})
    assert not report.valid
    assert report.invalid_points == 1


def test_empty_or_unknown_shape_is_not_valid():
    assert not validate_track({"metadata": "track"}).valid
