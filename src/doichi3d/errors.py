"""User-facing errors: short, actionable messages agents can fix on their own."""


class DoichiError(Exception):
    """Raised for expected, user-fixable problems (bad input, missing backend...)."""
