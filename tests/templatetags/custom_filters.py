from django import template
from django.utils.safestring import SafeData

register = template.Library()


@register.filter
def cut(value, arg):
    """Removes all values of arg from the given string"""
    return value.replace(arg, "")


@register.filter
def double(value):
    return value * 2


@register.filter(is_safe=True)
def without_first(value):
    return value[1:]


@register.filter
def is_safe_data(value, arg):
    return isinstance(value, SafeData), isinstance(arg, SafeData)


@register.filter
def multiply(value, by=3):
    return value * by


@register.filter
def divide_by_zero(value, zero=0):
    return value / zero
