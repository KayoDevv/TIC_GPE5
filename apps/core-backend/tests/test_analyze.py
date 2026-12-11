from unittest.mock import AsyncMock, MagicMock, patch

from fastapi import HTTPException
from httpx import ASGITransport, AsyncClient

from backend.auth import JWTPayload
from backend.dependencies import get_current_user
from backend.main import create_app
from backend.routes.analyze import MAX_BODY_TEXT_LENGTH, MAX_SUBJECT_LENGTH

# --- Helpers ---

VALID_FORM_DATA = {
    "sender": "alice@example.com",
    "subject": "Facture Janvier",
    "body_text": "Veuillez trouver ci-joint la facture.",
}

SMALL_FILE = ("file", ("facture.pdf", b"fake pdf content", "application/pdf"))

MOCK_USER = JWTPayload(sub="user-123", tenant_id="tenant-abc")


def _create_test_app(authenticated: bool = True):
    """Create a test app with mocked dependencies."""
    with (
        patch("backend.main.KafkaPublisher") as mock_pub_cls,
        patch("backend.main.create_s3_client") as mock_s3_factory,
    ):
        mock_publisher = AsyncMock()
        mock_pub_cls.return_value = mock_publisher
        mock_s3_factory.return_value = MagicMock()
        app = create_app()

    app.state.publisher = mock_publisher
    app.state.s3_client = MagicMock()
    app.state.verdict_mailbox = AsyncMock()

    if authenticated:
        app.dependency_overrides[get_current_user] = lambda: MOCK_USER

    return app, mock_publisher


class TestAnalyzeRoute:
    """Tests for POST /api/v1/analyze."""

    async def test_success_returns_202(self) -> None:
        """Valid request must return 202 with a job_id."""
        app, mock_publisher = _create_test_app()

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            mock_upload.return_value = "s3://zero-trust-files/some-id/facture.pdf"

            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 202
        body = response.json()
        assert "job_id" in body
        assert "message" in body
        mock_publisher.publish.assert_awaited_once()
        app.state.verdict_mailbox.claim.assert_awaited_once_with(body["job_id"], "tenant-abc")

    async def test_file_too_large_returns_400(self) -> None:
        """A file exceeding 35 MB must be rejected with 400."""
        app, _ = _create_test_app()

        big_file = ("file", ("big.exe", b"x" * (35 * 1024 * 1024 + 1), "application/octet-stream"))

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data=VALID_FORM_DATA,
                files=[big_file],
                headers={"Authorization": "Bearer fake-token"},
            )

        assert response.status_code == 400
        assert response.json()["detail"]["error"] == "FILE_TOO_LARGE"

    async def test_missing_fields_returns_400(self) -> None:
        """Missing form fields must return 400."""
        app, _ = _create_test_app()

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data={"sender": "alice@example.com"},
                files=[SMALL_FILE],
                headers={"Authorization": "Bearer fake-token"},
            )

        assert response.status_code == 400
        assert response.json()["detail"]["error"] == "MISSING_FIELDS"

    async def test_oversized_body_text_returns_400(self) -> None:
        """An unbounded body_text would inflate the detonation Job past the etcd limit."""
        app, _ = _create_test_app()

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data={**VALID_FORM_DATA, "body_text": "A" * (MAX_BODY_TEXT_LENGTH + 1)},
                files=[SMALL_FILE],
                headers={"Authorization": "Bearer fake-token"},
            )

        assert response.status_code == 400
        assert response.json()["detail"]["error"] == "FIELD_TOO_LONG"

    async def test_oversized_subject_returns_400(self) -> None:
        """Every field of the email context is bounded, not just the body."""
        app, _ = _create_test_app()

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data={**VALID_FORM_DATA, "subject": "S" * (MAX_SUBJECT_LENGTH + 1)},
                files=[SMALL_FILE],
                headers={"Authorization": "Bearer fake-token"},
            )

        assert response.status_code == 400
        assert response.json()["detail"]["error"] == "FIELD_TOO_LONG"

    async def test_missing_auth_returns_401(self) -> None:
        """A request without Authorization header must return 401."""
        app, _ = _create_test_app(authenticated=False)

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data=VALID_FORM_DATA,
                files=[SMALL_FILE],
            )

        assert response.status_code == 401

    async def test_invalid_jwt_returns_401(self) -> None:
        """An invalid JWT must return 401."""
        app, _ = _create_test_app(authenticated=False)

        async def _raise_401():
            raise HTTPException(
                status_code=401,
                detail={"error": "INVALID_TOKEN", "message": "Invalid token"},
            )

        app.dependency_overrides[get_current_user] = _raise_401

        transport = ASGITransport(app=app)
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            response = await client.post(
                "/api/v1/analyze",
                data=VALID_FORM_DATA,
                files=[SMALL_FILE],
                headers={"Authorization": "Bearer bad-token"},
            )

        assert response.status_code == 401

    async def test_s3_failure_returns_500(self) -> None:
        """If S3 upload fails, the route must return 500."""
        app, _ = _create_test_app()

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            mock_upload.side_effect = Exception("S3 is down")

            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 500
        assert response.json()["error"] == "UPLOAD_FAILED"

    async def test_kafka_failure_returns_500(self) -> None:
        """If Kafka publish fails, the route must return 500."""
        app, mock_publisher = _create_test_app()
        mock_publisher.publish.side_effect = Exception("Kafka is down")

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            mock_upload.return_value = "s3://zero-trust-files/some-id/facture.pdf"

            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 500
        assert response.json()["error"] == "KAFKA_PUBLISH_FAILED"

    async def test_job_registration_failure_returns_500(self) -> None:
        """If the job cannot be claimed, nothing is uploaded and the route returns 500."""
        app, mock_publisher = _create_test_app()
        app.state.verdict_mailbox.claim.side_effect = Exception("Redis is down")

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 500
        assert response.json()["error"] == "JOB_REGISTRATION_FAILED"
        mock_upload.assert_not_awaited()
        mock_publisher.publish.assert_not_awaited()

    async def test_verdict_cache_hit_short_circuits_upload_and_kafka(self) -> None:
        app, mock_publisher = _create_test_app()
        cache = AsyncMock()
        cache.get.return_value = {
            "job_id": "previous-job",
            "final_decision": "allowed",
            "user_explanation": None,
            "technical_summary": None,
            "timestamp": "2026-12-03T12:00:00Z",
        }
        app.state.verdict_cache = cache

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 202
        body = response.json()
        mock_upload.assert_not_awaited()
        mock_publisher.publish.assert_not_awaited()
        app.state.verdict_mailbox.deliver.assert_awaited_once()
        delivered_id, delivered_payload = app.state.verdict_mailbox.deliver.await_args.args
        assert delivered_id == body["job_id"]
        assert delivered_payload["job_id"] == body["job_id"]
        assert delivered_payload["final_decision"] == "allowed"

    async def test_verdict_cache_failure_falls_back_to_full_pipeline(self) -> None:
        app, mock_publisher = _create_test_app()
        cache = AsyncMock()
        cache.get.side_effect = RuntimeError("Redis blip")
        cache.track_job.side_effect = RuntimeError("Redis blip")
        app.state.verdict_cache = cache

        with patch("backend.routes.analyze.upload_file", new_callable=AsyncMock) as mock_upload:
            mock_upload.return_value = "s3://zero-trust-files/id/facture.pdf"
            transport = ASGITransport(app=app)
            async with AsyncClient(transport=transport, base_url="http://test") as client:
                response = await client.post(
                    "/api/v1/analyze",
                    data=VALID_FORM_DATA,
                    files=[SMALL_FILE],
                    headers={"Authorization": "Bearer fake-token"},
                )

        assert response.status_code == 202
        mock_upload.assert_awaited_once()
        mock_publisher.publish.assert_awaited_once()
