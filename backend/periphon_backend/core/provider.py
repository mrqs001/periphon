"""A transport adapter owns and confirms all reads/writes for its local device IDs."""
from typing import Any, Protocol


class DeviceProvider(Protocol):
    def discover(self) -> list[dict[str, Any]]:
        """Return current device descriptors, including available controls."""
        ...

    def set_control(self, local_id: str, key: str, value: Any) -> dict[str, Any]:
        """Address this physical device and return its fresh, confirmed descriptor."""
        ...

    def close(self) -> None:
        """Release any retained transports."""
        ...
