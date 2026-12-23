"""Modules that are imported when they are first used: numpy takes longer to import than everything else here together."""
class _Lazy:
    def __init__(self, name): self.__dict__['_name'] = name
    def __getattr__(self, name):
        import importlib
        v = getattr(importlib.import_module(self._name), name)
        if name[:2] != '__': setattr(self, name, v)
        return v
np, json, re, random = map(_Lazy, ('numpy', 'json', 're', 'random'))
