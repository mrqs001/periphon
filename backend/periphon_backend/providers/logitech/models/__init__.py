"""Register a model module here to enable its supported devices."""
from . import mx_keys, mx_master_3s

MODELS = (mx_master_3s, mx_keys)


def match(name):
    return next((model for model in MODELS if name.casefold().startswith(model.NAME_PREFIX)), None)
