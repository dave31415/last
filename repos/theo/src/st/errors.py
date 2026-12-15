"""Errors the library raises for problems a person can act on. The `st` CLI prints the message
and exits with status 1; Theo turns them into HTTP statuses (NotFound 404, NotReady 503)."""


class StError(Exception):
    """Base class: the message is meant for the reader."""


class NotFound(StError):
    """No such node, work, topic or catalog entry."""


class NotReady(StError):
    """Something must be built or set up first: the index, the vectors, an API key."""


class CatalogError(StError):
    """catalog.yaml contradicts itself or lacks a file entry."""
