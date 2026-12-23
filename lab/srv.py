import ssl,threading,struct,base64,http.server,urllib.parse,datetime,sys
from cryptography import x509; from cryptography.x509.oid import NameOID
from cryptography.hazmat.primitives import hashes,serialization; from cryptography.hazmat.primitives.asymmetric import ec
import ipaddress
k=ec.generate_private_key(ec.SECP256R1()); n=x509.Name([x509.NameAttribute(NameOID.COMMON_NAME,'localhost')]); now=datetime.datetime.utcnow()
c=x509.CertificateBuilder().subject_name(n).issuer_name(n).public_key(k.public_key()).serial_number(5).not_valid_before(now-datetime.timedelta(1)).not_valid_after(now+datetime.timedelta(9)).add_extension(x509.SubjectAlternativeName([x509.DNSName('localhost'),x509.IPAddress(ipaddress.ip_address('127.0.0.1'))]),False).sign(k,hashes.SHA256())
open('c.pem','wb').write(c.public_bytes(serialization.Encoding.PEM)); open('k.pem','wb').write(k.private_bytes(serialization.Encoding.PEM,serialization.PrivateFormat.PKCS8,serialization.NoEncryption()))
Q=[]
def ans(q):
    i=12; lab=[]
    while q[i]: lab.append(q[i+1:i+1+q[i]].decode()); i+=1+q[i]
    t=struct.unpack('>H',q[i+1:i+3])[0]; Q.append('.'.join(lab)); qs=q[12:i+5]
    a=b'\xc0\x0c'+struct.pack('>HHIH',1,1,60,4)+bytes([127,0,0,1]) if t==1 else b''
    return q[:2]+b'\x81\x80'+struct.pack('>HHHH',1,1 if a else 0,0,0)+qs+a
class D(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def r(s,b):
        s.send_response(200);s.send_header('Content-Type','application/dns-message');s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b)
    def do_POST(s): s.r(ans(s.rfile.read(int(s.headers['Content-Length']))))
    def do_GET(s):
        q=urllib.parse.parse_qs(urllib.parse.urlparse(s.path).query)['dns'][0]; s.r(ans(base64.urlsafe_b64decode(q+'='*(-len(q)%4))))
    def log_message(s,*a):pass
class W(http.server.BaseHTTPRequestHandler):
    def do_GET(s): s.send_response(200);s.end_headers();s.wfile.write(b'<title>reached</title>ok')
    def log_message(s,*a):pass
d=http.server.ThreadingHTTPServer(('127.0.0.1',8443),D);x=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);x.load_cert_chain('c.pem','k.pem');d.socket=x.wrap_socket(d.socket,server_side=True)
threading.Thread(target=d.serve_forever,daemon=True).start()
threading.Thread(target=http.server.ThreadingHTTPServer(('127.0.0.1',8088),W).serve_forever,daemon=True).start()
