#!/usr/bin/env python3
"""Exercise the pinned USBMux / lockdown / AFC client against a synthetic Unix socket."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import posixpath
import socket
import socketserver
import shutil
import struct
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[2]
MODULE = ROOT / 'mobile/afc'
UDID = '00000000-0000000000000001'
MEDIA = b'synthetic-camera-frame\n' * 10000
PHOTO = '/DCIM/fixture.jpg'
AFC_HEADER = struct.Struct('<8sQQQQ')


def read(file, length):
    data = file.read(length)
    if len(data) != length:
        raise EOFError
    return data


class Phone(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            self.usbmux()
        except (EOFError, ConnectionResetError, BrokenPipeError):
            pass

    def usbmux(self):
        while True:
            length, version, kind, tag = struct.unpack('<4I', read(self.rfile, 16))
            request = plistlib.loads(read(self.rfile, length - 16))
            method = request['MessageType']
            if method == 'ListDevices':
                reply = {'DeviceList': [{'DeviceID': 1, 'Properties': {'DeviceID': 1, 'ConnectionType': 'USB', 'SerialNumber': UDID}}]}
            elif method == 'ReadPairRecord':
                if self.server.paired:
                    reply = {'PairRecordData': plistlib.dumps({'HostID': 'Fixture', 'SystemBUID': 'FixtureHost'})}
                else:
                    reply = {'MessageType': 'Result', 'Number': 2}
            elif method == 'Connect':
                reply = {'MessageType': 'Result', 'Number': 0}
            else:
                raise AssertionError(method)
            data = plistlib.dumps(reply)
            self.wfile.write(struct.pack('<4I', len(data) + 16, version, kind, tag) + data)
            if method == 'Connect':
                port = socket.ntohs(request['PortNumber'])
                if port == 62078:
                    self.lockdown()
                elif port == 1234:
                    self.afc()
                else:
                    raise AssertionError(port)
                return

    def lockdown(self):
        while True:
            request = plistlib.loads(read(self.rfile, struct.unpack('>I', read(self.rfile, 4))[0]))
            verb = request['Request']
            response = {'Request': verb}
            if verb == 'GetValue':
                response['Value'] = {'ProductVersion': '17.4', 'DeviceName': 'Fixture iPhone'}[request['Key']]
            elif verb == 'QueryType':
                response['Type'] = 'com.apple.mobile.lockdown'
            elif verb == 'StartSession':
                response.update(SessionID='fixture-session', EnableSessionSSL=False)
            elif verb == 'StartService':
                assert request['Service'] == 'com.apple.afc'
                response.update(Port=1234, EnableServiceSSL=False)
            elif verb != 'StopSession':
                raise AssertionError(verb)
            data = plistlib.dumps(response)
            self.wfile.write(struct.pack('>I', len(data)) + data)

    def afc(self):
        offset, opened = 0, None
        fs = self.server.files
        while True:
            magic, total, _, seq, op = AFC_HEADER.unpack(read(self.rfile, 40))
            assert magic == b'CFA6LPAA'
            arg = read(self.rfile, total - 40)
            data, payload, reply, status = b'', b'', 2, 0
            if op == 3:
                parent = arg.rstrip(b'\0').decode()
                names = ['.', '..'] + [posixpath.basename(p) for p in fs if p != '/' and posixpath.dirname(p) == parent]
                payload = ('\0'.join(names) + '\0').encode()
            elif op == 10:
                name = arg.rstrip(b'\0').decode()
                content = fs[name]
                attrs = dict(st_ifmt='S_IFDIR' if content is None else 'S_IFREG', st_size=str(len(content or b'')), st_birthtime='1', st_mtime='1', st_blocks='1', st_nlink='1')
                payload = ''.join(f'{k}\0{v}\0' for k, v in attrs.items()).encode()
            elif op == 13:
                mode, = struct.unpack('<Q', arg[:8]); opened = arg[8:].rstrip(b'\0').decode()
                if mode == 3:
                    assert opened not in fs and posixpath.dirname(opened) in fs
                    fs[opened] = b''
                else:
                    assert mode == 1 and fs[opened] is not None
                reply, data, offset = 14, struct.pack('<Q', 7), 0
            elif op == 15:
                handle, count = struct.unpack('<QQ', arg)
                assert handle == 7 and opened
                payload = fs[opened][offset:offset + count]
                offset += len(payload)
            elif op == 16:
                assert arg[:8] == struct.pack('<Q', 7) and opened
                fs[opened] += arg[8:]
                reply = 1
            elif op == 20:
                reply, opened = 1, None
            elif op == 9:
                name = arg.rstrip(b'\0').decode(); reply = 1
                if name in fs: status = 16
                else: fs[name] = None
            elif op == 8:
                name = arg.rstrip(b'\0').decode(); reply = 1
                if name in fs: del fs[name]
                else: status = 8
            elif op == 28:
                assert arg[:8] == struct.pack('<Q', 1)
                src, dst = arg[8:].rstrip(b'\0').decode().split('\0')
                reply = 1
                if not self.server.links: status = 15
                elif dst in fs: status = 16
                else: fs[dst] = fs[src]
            else:
                raise AssertionError(f'unexpected AFC operation {op}')
            if reply == 1: data = struct.pack('<Q', status)
            self.wfile.write(AFC_HEADER.pack(magic, 40 + len(data) + len(payload), 40 + len(data), seq, reply) + data + payload)


class Host(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True
    paired = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--packaged', type=Path, help='Run the unchanged static Linux helper in an isolated chroot (requires root).')
    packaged = parser.parse_args().packaged
    # The helper's production USBMux socket remains hardcoded. Override just that literal in
    # the test build so this script can never connect to the host's Apple Mobile Device service.
    with tempfile.TemporaryDirectory(prefix='omni-afc-', dir='/tmp') as directory:
        temp = Path(directory)
        if packaged is not None:
            if os.geteuid() != 0: raise SystemExit('A disposable chroot for the unmodified Linux binary requires root.')
            (temp / 'var/run').mkdir(parents=True)
            address = temp / 'var/run/usbmuxd'
            shutil.copy2(packaged, temp / 'omnirecovery-afc')
            command = ['chroot', str(temp), '/omnirecovery-afc']
        else:
            address = temp / 'mux'
            upstream = Path(subprocess.check_output(['go', 'list', '-m', '-f', '{{.Dir}}', 'github.com/electricbubble/gidevice'], cwd=MODULE, text=True).strip()) / 'pkg/libimobiledevice/usbmux.go'
            source = upstream.read_text()
            assert source.count('"/var/run/usbmuxd"') == 1
            # Keep the module cache immutable. A temporary copy with a local module replacement
            # lets modern Go versions build the exactly pinned source with the test socket.
            fixture_module = temp / 'client'
            fixture_module.mkdir()
            for p in MODULE.iterdir():
                if p.is_file(): shutil.copy2(p, fixture_module / p.name)
            transport = temp / 'gidevice'
            shutil.copytree(upstream.parents[2], transport)
            modified = transport / 'pkg/libimobiledevice/usbmux.go'
            modified.chmod(0o600)
            modified.write_text(source.replace('"/var/run/usbmuxd"', json.dumps(str(address))))
            with (fixture_module / 'go.mod').open('a') as manifest:
                manifest.write('\nreplace github.com/electricbubble/gidevice => ../gidevice\n')
            helper = temp / 'omnirecovery-afc'
            subprocess.run(['go', 'build', '-mod=readonly', '-o', str(helper), '.'], cwd=fixture_module, check=True, env=dict(os.environ, CGO_ENABLED='0', GOWORK='off'))
            command = [helper]
        with Host(str(address), Phone) as server:
            server.files = {'/': None, '/DCIM': None, PHOTO: MEDIA}
            server.links = True
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            def call(*args):
                return json.loads(subprocess.check_output([*command, '--json', *args], timeout=10))
            assert call('devices') == [{'id': UDID, 'name': 'Fixture iPhone'}]
            assert call('list', UDID, '/') == [{'id': '/DCIM', 'name': 'DCIM', 'is_dir': True, 'size': None}]
            assert call('list', UDID, '/DCIM')[0]['size'] == len(MEDIA)
            target = temp / 'export.jpg'
            client_target = '/export.jpg' if packaged else target
            assert call('export', UDID, PHOTO, client_target) == len(MEDIA)
            assert hashlib.sha256(target.read_bytes()).digest() == hashlib.sha256(MEDIA).digest()
            assert 'error' in call('export', UDID, PHOTO, client_target)
            assert 'error' in call('list', 'other-device', '/')
            assert call('mkdir', UDID, '/', 'Imports')['id'] == '/Imports'
            assert 'error' in call('mkdir', UDID, '/', 'Imports')
            assert call('import', UDID, '/Imports', client_target)['id'] == '/Imports/export.jpg'
            assert hashlib.sha256(server.files['/Imports/export.jpg']).digest() == hashlib.sha256(MEDIA).digest()
            assert 'error' in call('import', UDID, '/Imports', client_target)
            server.links = False
            fallback = call('import', UDID, '/DCIM', client_target)['id']
            assert fallback.startswith('/DCIM/OmniRecovery Import ') and fallback.endswith('/export.jpg')
            assert server.files[fallback] == MEDIA
            server.paired = False
            assert 'Trust' in call('list', UDID, '/')['error']
            server.shutdown()
        print(f'USBMux device selection, trusted lockdown AFC, nested directories, {len(MEDIA)}-byte export, SHA-256, mkdir, verified imports, link-restricted fallback, no overwrite, wrong device and missing trust passed.')

if __name__ == '__main__':
    main()
