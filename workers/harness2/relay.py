"""MROS gateway relay: a model-backed worker's only way out.

It runs in its own container on two networks: the job's internal network, where the
worker reaches it as `gateway:8080`, and the default bridge, which can reach the Mac.
It forwards TCP to one fixed address, the MROS model gateway, and to nothing else.
So the worker can talk only to the gateway, and the gateway only to the providers
the user approved.

    python3 relay.py <gateway-host> <gateway-port> [<listen-host> <listen-port>]

It listens on 0.0.0.0:8080 unless told otherwise: R1's evaluation also runs it, in a rollout's
network namespace, on loopback at the port the rollout's `orx` asks (`workers/evaluation`).
"""
import asyncio
import sys

TARGET = (sys.argv[1], int(sys.argv[2]))
LISTEN = (sys.argv[3], int(sys.argv[4])) if len(sys.argv) > 4 else ("0.0.0.0", 8080)


async def pipe(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        writer.close()


async def handle(client_reader, client_writer):
    try:
        upstream_reader, upstream_writer = await asyncio.open_connection(*TARGET)
    except OSError:
        client_writer.close()
        return
    await asyncio.gather(pipe(client_reader, upstream_writer), pipe(upstream_reader, client_writer))


async def main():
    server = await asyncio.start_server(handle, *LISTEN)
    print(f"relay {LISTEN[0]}:{LISTEN[1]} -> {TARGET[0]}:{TARGET[1]}", flush=True)
    async with server:
        await server.serve_forever()


asyncio.run(main())
