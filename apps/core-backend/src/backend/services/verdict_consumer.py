"""Kafka handler delivering verdict.result events to the Redis mailbox and SHA-256 cache."""

from typing import Awaitable, Callable

from zt_shared.models.events import VerdictResultEvent

from backend.services.verdict_cache import VerdictCache
from backend.services.verdict_mailbox import VerdictMailbox


def build_verdict_handler(
    mailbox: VerdictMailbox,
    cache: VerdictCache | None = None,
) -> Callable[[VerdictResultEvent], Awaitable[None]]:
    async def handle(event: VerdictResultEvent) -> None:
        job_id = str(event.job_id)
        payload = event.model_dump(mode="json")
        await mailbox.deliver(job_id, payload)
        if cache is not None:
            await cache.store_from_job(job_id, payload)

    return handle
