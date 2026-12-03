import json
from pathlib import Path

from endurance_sim import replay


class _Response:
    status = 204

    def __enter__(self):
        return self

    def __exit__(self, *_args):
        return False


def test_replay_rewrites_relative_epoch_times_and_uses_bearer_auth(tmp_path, monkeypatch):
    scenario = tmp_path / "scenario.jsonl"
    scenario.write_text(
        json.dumps(
            {
                "elapsed_ms": 1000,
                "telemetry": [
                    {"name": "DRIVER_A", "t": 1000, "pitSince": 500, "position": {"x": 1, "y": 2, "z": 3}}
                ],
                "speed": [{"name": "", "car": 1, "speed": 50}],
                "lapdone": [{"name": "DRIVER_A", "car": 1, "lap": 1, "time": 90000, "at": 1000}],
            }
        )
        + "\n",
        encoding="utf-8",
    )
    sent = []

    def fake_urlopen(request, timeout):
        sent.append((request, timeout))
        return _Response()

    monkeypatch.setattr(replay, "urlopen", fake_urlopen)
    result = replay.replay_scenario(
        scenario,
        "http://127.0.0.1:8080",
        "unit-test-secret",
        speed_factor=100_000,
    )
    assert result == {
        "frames": 1,
        "telemetry_requests": 1,
        "speed_requests": 1,
        "lapdone_requests": 1,
    }
    assert [request.full_url for request, _ in sent] == [
        "http://127.0.0.1:8080/api/telemetry",
        "http://127.0.0.1:8080/api/speed",
        "http://127.0.0.1:8080/api/lapdone",
    ]
    assert all(request.get_header("Authorization") == "Bearer unit-test-secret" for request, _ in sent)
    telemetry = json.loads(sent[0][0].data)
    lapdone = json.loads(sent[2][0].data)
    assert telemetry[0]["t"] > 1_000_000_000_000
    assert telemetry[0]["pitSince"] > 1_000_000_000_000
    assert lapdone["at"] > 1_000_000_000_000


def test_remote_backend_requires_explicit_opt_in():
    assert replay._is_local("127.0.0.1")
    assert not replay._is_local("10.0.0.4")
    assert not replay._is_local("race.example.com")
    assert not replay._is_local("8.8.8.8")

def test_replay_function_refuses_remote_target_without_opt_in(tmp_path):
    scenario = tmp_path / "empty.jsonl"
    scenario.write_text("", encoding="utf-8")
    try:
        replay.replay_scenario(scenario, "https://8.8.8.8", "token")
    except ValueError as error:
        assert "explicit allow_remote" in str(error)
    else:
        raise AssertionError("remote replay must require explicit opt-in")
