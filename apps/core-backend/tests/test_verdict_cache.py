"""Unit tests for the Redis SHA-256 verdict cache."""

import json
from unittest.mock import AsyncMock

from backend.services.verdict_cache import CACHE_KEY, JOB_META_KEY, VerdictCache


async def test_get_returns_none_on_cache_miss() -> None:
    redis = AsyncMock()
    redis.get.return_value = None
    cache = VerdictCache(redis, cache_ttl_seconds=7200, job_meta_ttl_seconds=900)

    assert await cache.get("tenant-1", "a" * 64) is None


async def test_get_returns_parsed_verdict_on_cache_hit() -> None:
    redis = AsyncMock()
    expected = {"job_id": "old", "final_decision": "allowed"}
    redis.get.return_value = json.dumps(expected)
    cache = VerdictCache(redis, cache_ttl_seconds=7200, job_meta_ttl_seconds=900)

    result = await cache.get("tenant-1", "a" * 64)

    assert result == expected
    redis.get.assert_awaited_once_with(CACHE_KEY.format(tenant_id="tenant-1", sha256="a" * 64))


async def test_track_job_and_store_from_job_caches_terminal_verdicts() -> None:
    redis = AsyncMock()
    cache = VerdictCache(redis, cache_ttl_seconds=7200, job_meta_ttl_seconds=900)

    await cache.track_job("job-1", "tenant-1", "b" * 64)
    redis.set.assert_awaited_once_with(
        JOB_META_KEY.format(job_id="job-1"),
        json.dumps({"tenant_id": "tenant-1", "sha256": "b" * 64}),
        ex=900,
    )

    redis.set.reset_mock()
    redis.get.return_value = json.dumps({"tenant_id": "tenant-1", "sha256": "b" * 64})
    verdict = {"job_id": "job-1", "final_decision": "allowed"}
    await cache.store_from_job("job-1", verdict)

    redis.set.assert_awaited_once_with(
        CACHE_KEY.format(tenant_id="tenant-1", sha256="b" * 64),
        json.dumps(verdict),
        ex=7200,
    )


async def test_store_from_job_skips_warning_and_unknown_jobs() -> None:
    redis = AsyncMock()
    cache = VerdictCache(redis, cache_ttl_seconds=7200, job_meta_ttl_seconds=900)

    await cache.store_from_job("job-warn", {"job_id": "job-warn", "final_decision": "warning"})
    redis.get.assert_not_awaited()
    redis.set.assert_not_awaited()

    redis.get.return_value = None
    await cache.store_from_job(
        "job-unknown", {"job_id": "job-unknown", "final_decision": "blocked"}
    )
    redis.set.assert_not_awaited()
