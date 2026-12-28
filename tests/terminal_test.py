"""Feed synchronized redraws through the same reader used by the real PTY."""
import os
import unittest

from terminal import frame_end, frame_start, painted, pending, receive, screens


class Frames(unittest.TestCase):
    def test_split_and_coalesced_updates_only_match_visible_text(self):
        read, write = os.pipe()
        self.addCleanup(os.close, read)
        screens[read] = [[" "] * 20]
        self.addCleanup(screens.pop, read)
        self.addCleanup(pending.pop, read, None)
        start = frame_start + b"\x1b[1;1H"
        with os.fdopen(write, "wb", buffering=0) as stream:
            stream.write(start + b"Ready" + frame_end + start + b"Appro")
            receive(read, None, b"Ready")
            self.assertIn(b"Ready", painted(read, b""))
            stream.write(b"ved" + frame_end)
            receive(read, None, b"Approved")
            stream.write(start + b"Approved" + frame_end + start + b"Cancelled" + frame_end)
        with self.assertRaises(AssertionError):
            receive(read, None, b"Approved")
        self.assertIn(b"Cancelled", painted(read, b""))


if __name__ == "__main__":
    unittest.main()
