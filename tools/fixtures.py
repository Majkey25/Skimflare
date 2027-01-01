from pathlib import Path
import sys
import subprocess
def generate(folder):
    folder=Path(folder)
    folder.mkdir(exist_ok=True)
    records=[
        ("INFO ", "worker", "Opening partition 12 of 32          148,520 records"),
        ("DEBUG", "cache", "Local index loaded                 24 segments"),
        ("INFO ", "sync", "Connected to staging               protocol v3"),
        ("INFO ", "reader", "Scanning archive                   region eu-west"),
        ("WARN ", "queue", "Consumer behind by 420 ms          retry 1 of 3"),
        ("INFO ", "index", "Committed snapshot                 rev 008432"),
        ("INFO ", "worker", "Replaying buffered messages        batch 416"),
        ("ERROR", "writer", "Storage quota exceeded             shard 12"),
        ("INFO ", "reader", "Waiting for available capacity"),
        ("DEBUG", "cache", "Released inactive segments         4.12 MiB"),
        ("INFO ", "queue", "Retry scheduled in 2 seconds"),
        ("INFO ", "sync", "Checkpoint saved                   80% complete"),
        ("INFO ", "index", "Compacting search index            17 tables"),
        ("INFO ", "writer", "Opening fallback store             shard 13"),
        ("INFO ", "writer", "Writing partition                  6,549 rows"),
        ("[OK] ", "sync", "Replication complete               32 of 32"),
        ("INFO ", "stats", "Total elapsed time                 14.81 s"),
        ("DEBUG", "queue", "Worker idle                        0 pending"),
        ("INFO ", "server", "Waiting for next dispatch"),
    ]
    text=''
    for i in range(160):
        lvl,svc,msg=records[i%len(records)]
        text+=f'14:02:{i//4:02}.{(i*131)%1000:03}   {lvl}   {svc:9}   {msg}\r\n'
    (folder/'replication.log').write_bytes(text.encode())
    # One match straddles both the first forward block and the first reverse block.
    (folder/'boundary.log').write_bytes(b'a' * (262144 - 2) + b'ERROR' + b'b' * (262144 - 3))
    (folder/'single-line.log').write_bytes(b'a' * 1048576 + b'ERROR')
    (folder/'two-byte.log').write_bytes('é'.encode())
    (folder/'mislabeled.pdf').write_bytes(b'ERROR this is text')
    (folder/'Zkouška 東京.log').write_bytes(('Jižní Čechy 🐈\r\n'*240+'KONEC').encode('utf-16'))
    (folder/'archive.bin').write_bytes(bytes(range(256))*10)
    pdf=bytearray(b'%PDF-1.4\n')
    offsets=[]
    def obj(content):
        offsets.append(len(pdf))
        pdf.extend(f'{len(offsets)} 0 obj\n'.encode()+content+b'\nendobj\n')
    obj(b'<</Type /Catalog /Pages 2 0 R>>')
    obj(b'<</Type /Pages /Count 2 /Kids [3 0 R 4 0 R]>>')
    for idx in (6,7):obj(b'<</Type /Page /Parent 2 0 R /MediaBox [0 0 640 400] /Resources <</Font <</F1 5 0 R>>>> /Contents '+str(idx).encode()+b' 0 R>>')
    obj(b'<</Type /Font /Subtype /Type1 /BaseFont /Helvetica>>')
    for label in ('01   /   North','02   /   South'):
        data=f'0.05 0.21 0.22 rg 0 0 640 400 re f 0.41 0.89 0.80 rg 40 95 120 5 re f BT /F1 48 Tf 40 246 Td (Field notes) Tj 0 -62 Td /F1 27 Tf ({label}) Tj ET\n'.encode()
        obj(b'<</Length '+str(len(data)).encode()+b'>>\nstream\n'+data+b'endstream')
    start=len(pdf)
    pdf+=b'xref\n0 8\n0000000000 65535 f \n'
    for pos in offsets: pdf+=f'{pos:010} 00000 n \n'.encode()
    pdf+=f'trailer\n<</Size 8 /Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n'.encode()
    (folder/'field-notes.pdf').write_bytes(pdf)
    with (folder/'continuous.log').open('xb') as f:
        batch=(text*8).encode()
        for i in range(1320):
            f.write(batch)
    # NTFS sparse ranges contain zeros. The header and tail are UTF-8 logs.
    for mb in [10,5120]:
        path=folder/f'events-{mb}.log'
        with path.open('xb') as f:
            if mb>10:subprocess.run(['fsutil','sparse','setflag',str(path)],check=True)
            f.write((text*2).encode())
            f.seek(mb*1024**2-len(text)-64)
            f.write(b' '*64+text.encode())
if __name__=='__main__':generate(sys.argv[1])
