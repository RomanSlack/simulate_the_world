"""List or extract members of a remote zip with HTTP range reads (no full download).

    python -I layers/ecology/tools/httpzip.py list <url>
    python -I layers/ecology/tools/httpzip.py get <url> <member> <out>
"""
import io
import sys
import zipfile

import requests


class HttpFile(io.RawIOBase):
    def __init__(self, url):
        self.url = url
        self.pos = 0
        self.size = int(requests.head(url, timeout=60, allow_redirects=True).headers["content-length"])

    def seekable(self):
        return True

    def readable(self):
        return True

    def seek(self, off, whence=0):
        self.pos = off if whence == 0 else (self.pos + off if whence == 1 else self.size + off)
        return self.pos

    def tell(self):
        return self.pos

    def readinto(self, b):
        if self.pos >= self.size:
            return 0
        end = min(self.pos + len(b), self.size) - 1
        r = requests.get(self.url, headers={"Range": f"bytes={self.pos}-{end}"}, timeout=300)
        r.raise_for_status()
        d = r.content
        b[: len(d)] = d
        self.pos += len(d)
        return len(d)


def open_zip(url):
    return zipfile.ZipFile(io.BufferedReader(HttpFile(url), 1 << 22))


if __name__ == "__main__":
    cmd, url = sys.argv[1], sys.argv[2]
    z = open_zip(url)
    if cmd == "list":
        for i in z.infolist():
            print(i.filename, i.file_size, i.compress_size, i.compress_type, i.header_offset)
    elif cmd == "get":
        member, out = sys.argv[3], sys.argv[4]
        tmp = out + ".part"
        with z.open(member) as src, open(tmp, "wb") as dst:
            while True:
                b = src.read(1 << 22)
                if not b:
                    break
                dst.write(b)
        import os
        os.replace(tmp, out)
