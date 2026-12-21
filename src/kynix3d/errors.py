"""User-facing errors: short, actionable messages agents can fix on their own."""


class KynixError(Exception):
    """Raised for expected, user-fixable problems (bad input, missing backend...)."""


# Legacy alias (pre-rename name); new code should use KynixError.
DoichiError = KynixError
