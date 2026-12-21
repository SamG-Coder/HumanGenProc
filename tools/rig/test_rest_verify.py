import struct
import unittest
import zlib

from rest_verify import check_rows, inflate, verify_matrix


class RestTests(unittest.TestCase):
    def test_single_stream_only(self):
        payload = zlib.compress(b"HGR1")
        self.assertEqual(inflate(payload, 4), b"HGR1")
        for data, limit in [(payload[:-1], 4), (payload + payload, 4), (payload, 3)]:
            with self.assertRaises(ValueError):
                inflate(data, limit)

    def test_positive_unique_deform_groups(self):
        def read(second, amount):
            data = struct.pack("<IIHHff", 0, 2, 2, second, 0.25, amount)
            return check_rows(memoryview(data), 0, 1, 2, {2, 3}, set())
        self.assertEqual(read(3, 0.75), 20)
        for joint, weight in [(2, 0.75), (5, 0.75), (3, float("nan")), (3, 0.25)]:
            with self.assertRaises(ValueError):
                read(joint, weight)

    def test_reflecting_a_rest_basis_is_rejected(self):
        identity = [float(i % 5 == 0) for i in range(16)]
        verify_matrix(identity)
        identity[0] = -1.
        with self.assertRaises(ValueError):
            verify_matrix(identity)
