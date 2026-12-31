def total(prices, discount=0):
    """The sum with a discount in percent."""
    return round(sum(prices) * (1 - discount / 100), 2)


def with_shipping(prices, discount=0, free_from=200, shipping=20):
    """What is paid: shipping is free from a value on, counted after the discount."""
    value = total(prices, discount)
    return value if value >= free_from else round(value + shipping, 2)
