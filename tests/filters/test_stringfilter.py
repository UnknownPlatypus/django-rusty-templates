import inspect

import pytest
from django import forms
from django.template import TemplateSyntaxError, engines
from django.template.defaultfilters import register, stringfilter
from django.utils.safestring import mark_safe

from tests.utils import BrokenDunderHtml, BrokenDunderStr


class DunderHtml(str):
    def __html__(self):
        return "<i>html</i>"


class SafeDunderStr:
    def __str__(self):
        return mark_safe("<b>safe</b>")


class Form(forms.Form):
    name = forms.CharField()


def string_filters():
    """Every Django `@stringfilter` the Rust engine can parse, so a new port is covered here."""
    wrapper = stringfilter(str).__code__
    for name, function in sorted(register.filters.items()):
        if function.__code__ is not wrapper:
            continue
        _, *arguments = inspect.signature(function).parameters.values()
        required = any(argument.default is argument.empty for argument in arguments)
        expression = f"{name}:'5'" if required else name
        try:
            engines["rusty"].from_string(f"{{{{ a|{expression} }}}}")
        except TemplateSyntaxError:
            continue  # not ported yet
        yield expression


STRING_FILTERS = list(string_filters())


@pytest.mark.parametrize("expression", STRING_FILTERS)
@pytest.mark.parametrize(
    "value",
    [
        pytest.param("<b>", id="str"),
        pytest.param("", id="empty"),
        pytest.param(mark_safe("<b>"), id="safe"),
        pytest.param(DunderHtml("<b>"), id="html"),
        pytest.param(BrokenDunderHtml("<b>"), id="broken_html"),
        pytest.param(SafeDunderStr(), id="safe_dunder_str"),
        pytest.param(Form()["name"], id="bound_field"),
        pytest.param(None, id="none"),
        pytest.param(1.5, id="float"),
    ],
)
def test_stringfilter_input(expression, value):
    template = f"{{{{ a|{expression} }}}}{{% autoescape off %}}{{{{ a|{expression}|escape }}}}{{% endautoescape %}}"
    django, rusty = (
        engines[name].from_string(template).render({"a": value})
        for name in ("django", "rusty")
    )
    assert rusty == django


@pytest.mark.parametrize("expression", STRING_FILTERS)
def test_stringfilter_broken_str(assert_render_error, expression):
    template = f"{{{{ a|{expression} }}}}"
    assert_render_error(
        template=template,
        context={"a": BrokenDunderStr()},
        exception=ZeroDivisionError,
        django_message="division by zero",
        rusty_message=f"""\
  × division by zero
   ╭────
 1 │ {template}
   ·    ┬
   ·    ╰── here
   ╰────
""",
    )
