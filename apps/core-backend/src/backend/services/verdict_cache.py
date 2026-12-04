"""Redis SHA-256 verdict cache aligned with the 120-minute RGPD retention window."""

import json
import logging
from typing import Any, cast

from redis.asyncio import Redis

logger = logging.getLogger(__name__)

CACHE_KEY = "core-backend:verdict-cache:{tenant_id}:{sha256}"
JOB_META_KEY = "core-backend:job:{job_id}:fingerprint"
CACHEABLE_DECISIONS = frozenset({"allowed", "blocked"})


class VerdictCache:
    def __init__(
        self,
        redis: Redis,
        cache_ttl_seconds: int,
        job_meta_ttl_seconds: int,
    ) -> None:
        self._redis = redis
        self._cache_ttl = cache_ttl_seconds
        self._job_meta_ttl = job_meta_ttl_seconds

    async def get(self, tenant_id: str, sha256: str) -> dict[str, Any] | None:
        key = CACHE_KEY.format(tenant_id=tenant_id, sha256=sha256)
        raw = cast(str | None, await self._redis.get(key))
        if raw is None:
            return None
        return cast(dict[str, Any], json.loads(raw))

    async def track_job(self, job_id: str, tenant_id: str, sha256: str) -> None:
        key = JOB_META_KEY.format(job_id=job_id)
        payload = json.dumps({"tenant_id": tenant_id, "sha256": sha256})
        await self._redis.set(key, payload, ex=self._job_meta_ttl)

    async def store_from_job(self, job_id: str, verdict: dict[str, Any]) -> None:
        if verdict.get("final_decision") not in CACHEABLE_DECISIONS:
            return

        meta_key = JOB_META_KEY.format(job_id=job_id)
        raw_meta = cast(str | None, await self._redis.get(meta_key))
        if raw_meta is None:
            return

        meta = cast(dict[str, str], json.loads(raw_meta))
        cache_key = CACHE_KEY.format(tenant_id=meta["tenant_id"], sha256=meta["sha256"])
        await self._redis.set(cache_key, json.dumps(verdict), ex=self._cache_ttl)
        logger.info("Cached %s verdict for sha256=%s", verdict["final_decision"], meta["sha256"])
