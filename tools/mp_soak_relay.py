"""Test-only loopback TCP delay, jitter and stall injection (no privileges)."""
from collections import deque
import errno
import random
import select
import socket
import threading
import time


class Schedule:
    """Delay chunks independently, clamping deadlines to preserve TCP order."""
    def __init__(self, delay_ms, jitter_ms, seed):
        self.delay = delay_ms / 1000
        self.jitter = jitter_ms / 1000
        self.random = random.Random(seed)
        self.last = 0

    def due(self, now):
        self.last = max(self.last, now + max(0, self.delay + self.random.uniform(
            -self.jitter, self.jitter)))
        return self.last


class DelayRelay:
    """One listener for the host's initial star connections.

    Each direction has its own delay schedule and bounded queue. Half-close
    follows all queued bytes; migration's new client-to-client connections
    are outside this relay and must not be claimed as delayed coverage.
    """
    def __init__(self, port, delay_ms=0, jitter_ms=0, seed=1,
                 stall_every=0, stall_seconds=(3, 10)):
        self.target = ("127.0.0.1", port)
        self.listener = socket.socket()
        self.listener.bind(("127.0.0.1", 0))
        self.listener.listen()
        self.listener.setblocking(False)
        self.port = self.listener.getsockname()[1]
        self.delay_ms, self.jitter_ms, self.seed = delay_ms, jitter_ms, seed
        self.stall_every, self.stall_seconds = stall_every, stall_seconds
        self.stop = threading.Event()
        self.errors = []
        self.stalls = 0
        self.thread = threading.Thread(target=self.run, name="mp-soak-relay")
        self.thread.start()

    def close(self):
        self.stop.set()
        self.thread.join()
        self.listener.close()

    def run(self):
        sockets, directions = [], []
        started = time.monotonic()
        next_stall, stalled_until = started + self.stall_every, started
        try:
            while not self.stop.is_set():
                now = time.monotonic()
                if self.stall_every and now >= next_stall:
                    duration = self.stall_seconds[self.stalls % len(self.stall_seconds)]
                    self.stalls += 1
                    stalled_until = now + duration
                    next_stall = stalled_until + self.stall_every
                readable = [self.listener] + [d[0] for d in directions
                    if not d[4] and sum(len(data or b"") for _, data in d[2]) < 1024 * 1024]
                ready, _, _ = select.select(readable, [], [], 0.005)
                if self.listener in ready:
                    client, _ = self.listener.accept()
                    sockets.append(client)
                    # The game host can still be starting when its first client joins.
                    deadline = time.monotonic() + 10
                    while not self.stop.is_set():
                        try:
                            server = socket.create_connection(self.target, timeout=0.1)
                            break
                        except (ConnectionRefusedError, TimeoutError):
                            if time.monotonic() >= deadline:
                                raise
                            self.stop.wait(0.01)
                    else:
                        break
                    sockets.append(server)
                    for sock in (client, server):
                        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                        sock.setblocking(False)
                    for source, target in ((client, server), (server, client)):
                        directions.append([source, target, deque(), Schedule(
                            self.delay_ms, self.jitter_ms, self.seed + len(directions)), False])
                for direction in list(directions):
                    if direction not in directions:
                        continue
                    source, target, queue, schedule, eof = direction
                    try:
                        if source in ready:
                            data = source.recv(65536)
                            if data:
                                queue.append((schedule.due(time.monotonic()), data))
                            else:
                                direction[4] = True
                                queue.append((schedule.due(time.monotonic()), None))
                        if time.monotonic() < stalled_until:
                            continue
                        while queue and queue[0][0] <= time.monotonic():
                            due, data = queue[0]
                            if data is None:
                                target.shutdown(socket.SHUT_WR)
                                directions.remove(direction)
                                break
                            try:
                                sent = target.send(data)
                            except BlockingIOError:
                                break
                            if sent == 0:
                                raise ConnectionResetError(errno.ECONNRESET, "closed relay stream")
                            if sent != len(data):
                                queue[0] = (due, data[sent:])
                                break
                            queue.popleft()
                    except OSError as error:
                        if error.errno not in (errno.EPIPE, errno.ECONNRESET,
                                              errno.ENOTCONN, errno.ECONNABORTED):
                            raise
                        # A peer reset/closed its own stream; leave other peers alive.
                        directions[:] = [d for d in directions if d[0] not in (source, target)]
                        source.close()
                        target.close()
        except OSError as error:
            if not self.stop.is_set():
                self.errors.append(str(error))
        finally:
            for sock in sockets:
                sock.close()
