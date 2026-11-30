from django.template.base import DebugLexer
from django.template.loader import get_template

from django_rusty_templates.django_rusty_templates import _lex


def render(template, context, *, using):
    template = get_template(template, using=using)
    return template.render(context)


def _merge_text(tokens):
    # Django splits text at each tag inside a verbatim block,
    # and rusty restarts text after an unclosed tag. Both render the same.
    merged = []
    for token_type, source in tokens:
        if token_type == "TEXT" and merged and merged[-1][0] == "TEXT":
            merged[-1] = ("TEXT", merged[-1][1] + source)
        else:
            merged.append((token_type, source))
    return merged


def assert_same_tokens(template):
    """Rusty's core lexer splits `template` into the same tokens as Django's."""
    django = [
        (token.token_type.name, template[slice(*token.position)])
        for token in DebugLexer(template).tokenize()
    ]
    assert _merge_text(_lex(template)) == _merge_text(django)


class BrokenDunderStr:
    def __str__(self):
        1 / 0


class BrokenDunderHtml(str):
    def __html__(self):
        1 / 0


class BrokenDunderBool:
    def __bool__(self):
        1 / 0
