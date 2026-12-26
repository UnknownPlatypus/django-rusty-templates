import inspect

import pytest
from django import forms
from django.template import TemplateSyntaxError, engines
from django.template.defaultfilters import register, stringfilter
from django.utils.safestring import mark_safe
from inline_snapshot import Is, snapshot

from tests.utils import BrokenDunderHtml, BrokenDunderStr


class DunderHtml(str):
    def __html__(self):
        return "<i>html</i>"


class SafeDunderStr:
    def __str__(self):
        return mark_safe("<b>safe</b>")


class Form(forms.Form):
    name = forms.CharField()


# Django `@stringfilter`s not ported to Rust yet: remove a filter from here when porting it.
UNPORTED = {
    "iriencode",
    "linebreaks",
    "linebreaksbr",
    "linenumbers",
    "ljust",
    "make_list",
    "rjust",
    "striptags",
    "truncatechars",
    "truncatechars_html",
    "truncatewords",
    "truncatewords_html",
    "urlencode",
    "urlize",
    "urlizetrunc",
}


def string_filters():
    wrapper = stringfilter(str).__code__
    for name, function in sorted(register.filters.items()):
        if function.__code__ is not wrapper or name in UNPORTED:
            continue
        _, *arguments = inspect.signature(function).parameters.values()
        required = any(argument.default is argument.empty for argument in arguments)
        yield f"{name}:'5'" if required else name


STRING_FILTERS = list(string_filters())


@pytest.mark.parametrize("name", sorted(UNPORTED))
def test_stringfilter_unported(name):
    with pytest.raises(TemplateSyntaxError, match=f"Invalid filter: '{name}'"):
        engines["rusty"].from_string(f"{{{{ a|{name} }}}}")


@pytest.mark.parametrize(
    "value,expected",
    [
        pytest.param("<b>", "&lt;b&gt;", id="str"),
        pytest.param("", "", id="empty"),
        pytest.param(mark_safe("<b>"), "<b>", id="safe"),
        pytest.param(DunderHtml("<b>"), "&lt;b&gt;", id="html"),
        pytest.param(BrokenDunderHtml("<b>"), "&lt;b&gt;", id="broken_html"),
        pytest.param(SafeDunderStr(), "<b>safe</b>", id="safe_dunder_str"),
        pytest.param(
            Form()["name"],
            '<input type="text" name="name" required id="id_name">',
            id="bound_field",
        ),
        pytest.param(None, "none", id="none"),
        pytest.param(1.5, "1.5", id="float"),
    ],
)
def test_stringfilter_input(assert_render, value, expected):
    """All string filters share this conversion, `lower` stands in for them."""
    assert_render("{{ a|lower }}", {"a": value}, expected)


@pytest.mark.parametrize("expression", STRING_FILTERS)
def test_stringfilter_broken_str(assert_render_error, expression):
    template = f"{{{{ a|{expression} }}}}"
    assert_render_error(
        template=template,
        context={"a": BrokenDunderStr()},
        exception=ZeroDivisionError,
        django_message=snapshot("division by zero"),
        rusty_message=snapshot(
            Is(f"""\
  × division by zero
   ╭────
 1 │ {template}
   ·    ┬
   ·    ╰── here
   ╰────
""")
        ),
    )
