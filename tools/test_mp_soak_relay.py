"""Deterministic scheduling and real loopback stream checks."""
import socket
import time
import unittest

from mp_soak_relay import DelayRelay, Schedule


class RelayTests(unittest.TestCase):
    def test_jitter_is_seeded_bounded_and_never_reorders(self):
        first, second = Schedule(50, 20, 7), Schedule(50, 20, 7)
        deadlines = [first.due(1 + n * 0.001) for n in range(100)]
        self.assertEqual(deadlines, [second.due(1 + n * 0.001) for n in range(100)])
        self.assertEqual(deadlines, sorted(deadlines))
        for n, due in enumerate(deadlines):
            self.assertGreaterEqual(due, 1 + n * 0.001 + 0.03)
            self.assertLessEqual(due, 1 + n * 0.001 + 0.07)

    def pair(self, **kwargs):
        server = socket.socket()
        server.bind(("127.0.0.1", 0))
        server.listen()
        server.settimeout(5)
        self.addCleanup(server.close)
        relay = DelayRelay(server.getsockname()[1], **kwargs)
        self.addCleanup(relay.close)
        client = socket.create_connection(("127.0.0.1", relay.port), timeout=5)
        peer, _ = server.accept()
        peer.settimeout(5)
        self.addCleanup(client.close)
        self.addCleanup(peer.close)
        return relay, server, client, peer

    def test_full_duplex_delays_bytes_and_delivers_them_before_half_close(self):
        relay, _, client, peer = self.pair(delay_ms=30)
        payload = bytes(range(256)) * 2048
        started = time.monotonic()
        client.sendall(payload)
        client.shutdown(socket.SHUT_WR)
        received = bytearray()
        while chunk := peer.recv(65536):
            received.extend(chunk)
        self.assertEqual(received, payload)
        self.assertGreaterEqual(time.monotonic() - started, 0.03)
        peer.sendall(b"reply")
        peer.shutdown(socket.SHUT_WR)
        self.assertEqual(client.recv(100), b"reply")
        self.assertEqual(client.recv(100), b"")
        self.assertEqual(relay.errors, [])

    def test_periodic_stalls_resume_and_one_closed_peer_does_not_end_others(self):
        relay, server, client, peer = self.pair(stall_every=0.02, stall_seconds=(0.03, 0.05))
        client.close()
        peer.close()
        other = socket.create_connection(("127.0.0.1", relay.port), timeout=5)
        target, _ = server.accept()
        target.settimeout(5)
        self.addCleanup(other.close)
        self.addCleanup(target.close)
        for _ in range(20):
            other.sendall(b"x")
            self.assertEqual(target.recv(1), b"x")
            time.sleep(0.01)
        self.assertGreaterEqual(relay.stalls, 2)
        self.assertEqual(relay.errors, [])


if __name__ == "__main__":
    unittest.main()
