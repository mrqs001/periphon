"""Explicit registry of descriptor-based providers. Load optional dependencies on demand."""

from collections.abc import Callable

from ..core.provider import DeviceProvider


def logitech() -> DeviceProvider:
    from .logitech import LogitechProvider
    return LogitechProvider()


PROVIDERS: dict[str, Callable[[], DeviceProvider]] = {"logitech": logitech}
