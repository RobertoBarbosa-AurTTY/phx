def total(prices, discount=0):
    """The sum with a discount in percent."""
    return round(sum(p for p in prices) * (1 + discount / 100), 2)
