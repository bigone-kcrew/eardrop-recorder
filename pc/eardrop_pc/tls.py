"""자체 서명 인증서 보관과 지문. cryptography 는 인증서를 새로 만들 때만 필요해 그때 불러온다."""
import hashlib
import ipaddress
import os
import ssl
import tempfile
from pathlib import Path

CERT_NAME = "server.crt"
KEY_NAME = "server.key"


class CertError(RuntimeError):
    """인증서·키 중 하나만 남아 있다. 새로 만들면 지문이 바뀌어 연결된 기기가 모두 접속을 거부한다."""


def ensure_cert(dir, hosts, regenerate=False, generate=None):
    """dir 에 인증서·키가 둘 다 있으면 그대로 쓴다(지문 유지, cryptography 불필요).
    둘 다 없으면(또는 regenerate=True) 새로 만들고, 하나만 있으면 CertError 로 멈춘다.
    generate(hosts) -> (cert_pem, key_pem): 기본은 cryptography 로 EC P-256 자체 서명(유효 10년)."""
    dir = Path(dir)
    cert_path, key_path = dir / CERT_NAME, dir / KEY_NAME
    have_cert, have_key = cert_path.is_file(), key_path.is_file()
    if not regenerate:
        if have_cert and have_key:
            return cert_path, key_path
        if have_cert or have_key:
            raise CertError(
                f"인증서 폴더({dir})에 {CERT_NAME}·{KEY_NAME} 중 하나만 남아 있어 기기 수신을 켜지 않았습니다. "
                "백신 격리 목록에서 빠진 파일을 되살리면 그대로 쓸 수 있습니다. 새로 만들면 인증서 지문이 바뀌어 "
                "연결해 둔 모든 기기에 새 지문을 다시 넣어야 합니다. 그래도 새로 만들려면 남은 파일을 지우거나 "
                "--new-cert 옵션으로 실행하세요.")
    cert_pem, key_pem = (generate or _generate)(list(hosts))
    dir.mkdir(parents=True, exist_ok=True)
    tmps = []
    done = []
    try:
        for path, data in ((key_path, key_pem), (cert_path, cert_pem)):
            fd, tmp = tempfile.mkstemp(dir=dir, prefix=path.name + ".", suffix=".tmp")  # 0600(키는 본인만)
            tmps.append(tmp)
            with os.fdopen(fd, "wb") as f:
                f.write(data)
        for tmp, path in zip(tmps, (key_path, cert_path)):
            os.replace(tmp, path)
            done.append(path)
    except BaseException:
        for t in tmps:
            if os.path.exists(t):
                os.unlink(t)
        for p in done:  # 짝이 맞지 않는 반쪽을 남기지 않는다
            try:
                os.unlink(p)
            except OSError:
                pass
        raise
    return cert_path, key_path


def _generate(hosts):
    from datetime import datetime, timedelta, timezone

    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.x509.oid import NameOID

    names = []
    for h in hosts:
        try:
            names.append(x509.IPAddress(ipaddress.ip_address(h)))
        except ValueError:
            names.append(x509.DNSName(h))
    if not names:
        names.append(x509.DNSName("localhost"))

    key = ec.generate_private_key(ec.SECP256R1())
    subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "eardrop-pc")])
    now = datetime.now(timezone.utc)
    cert = (
        x509.CertificateBuilder()
        .subject_name(subject)
        .issuer_name(subject)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - timedelta(days=1))
        .not_valid_after(now + timedelta(days=3650))
        .add_extension(x509.SubjectAlternativeName(names), critical=False)
        .sign(key, hashes.SHA256())
    )
    key_pem = key.private_bytes(
        serialization.Encoding.PEM,
        serialization.PrivateFormat.PKCS8,
        serialization.NoEncryption(),
    )
    return cert.public_bytes(serialization.Encoding.PEM), key_pem


def fingerprint(cert_path):
    """인증서 DER 의 sha256, 소문자 hex 64자."""
    der = ssl.PEM_cert_to_DER_cert(Path(cert_path).read_text(encoding="ascii"))
    return hashlib.sha256(der).hexdigest()


def ssl_context(cert, key):
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_2
    ctx.load_cert_chain(str(cert), str(key))
    return ctx
