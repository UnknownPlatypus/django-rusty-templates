import pytest

# Show the token diff when assert_same_tokens fails, as pytest only rewrites test modules and conftest.
pytest.register_assert_rewrite("tests.utils")
