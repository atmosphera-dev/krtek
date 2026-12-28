# SPDX-License-Identifier: GPL-3.0-or-later
"""The time that the fake service goes by. It can stand still, so that every run shows the same."""
import datetime

_fixed = None


def parse(text):
    """A moment such as 2026-12-28T12:00:00Z."""
    return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(
        tzinfo=datetime.timezone.utc)


def stop_at(moment):
    """Stops at a moment, or goes on with None."""
    global _fixed  # pylint: disable=global-statement
    _fixed = moment


def now():
    return _fixed or datetime.datetime.now(datetime.timezone.utc)
