import unittest
from cart import total


class Total(unittest.TestCase):
    def test_without_discount(self):
        self.assertEqual(total([10, 5.5]), 15.5)

    def test_discount(self):
        self.assertEqual(total([100, 100], 10), 220)


if __name__ == "__main__":
    unittest.main()
