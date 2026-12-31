import unittest
from cart import total, with_shipping


class Total(unittest.TestCase):
    def test_without_discount(self):
        self.assertEqual(total([10, 5.5]), 15.5)

    def test_discount(self):
        self.assertEqual(total([100, 100], 10), 180)

    def test_shipping(self):
        self.assertEqual(with_shipping([100]), 120)
        self.assertEqual(with_shipping([200]), 200)
        self.assertEqual(with_shipping([200], 10), 200)


if __name__ == "__main__":
    unittest.main()
