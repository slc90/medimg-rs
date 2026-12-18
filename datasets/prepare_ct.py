"""Convert only the documented TCIA RIDER Lung CT v3 series (see README.md).
Run from the project root with pydicom==3.0.2; no network, no resampling.
"""
from array import array
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import sys
from zipfile import ZipFile

from pydicom import dcmread


local = Path('datasets/local')
with ZipFile(local / 'rider-ct.zip') as archive:
    parts = [p for p in archive.infolist() if p.filename.lower().endswith('.dcm')]
    if len(parts) != 49 or sum(p.file_size for p in parts) != 25_808_298:
        raise SystemExit('Expected 49 DICOM slices of the documented series')
    blobs = [archive.read(part) for part in parts]

# The ZIP can have different timestamps or entry order. Pin the exact DICOMs,
# not the container. Only this verified series has the layout assumed below.
digests = sorted(sha256(blob).digest() for blob in blobs)
if sha256(b''.join(digests)).hexdigest() != '332388b916ac0ca25c7f2d774099527932b9ab992353b7f467b1386a0dc86afe':
    raise SystemExit('Unexpected DICOM content; check the source before proceeding')

slices = [dcmread(BytesIO(blob)) for blob in blobs]
slices.sort(key=lambda s: s.ImagePositionPatient[2])  # LPS +z, opposite to instance numbers
first = slices[0]
x, y, z = first.ImagePositionPatient
dy, dx = first.PixelSpacing
dz = slices[1].ImagePositionPatient[2] - z
header = f'''ObjectType = Image
NDims = 3
BinaryData = True
BinaryDataByteOrderMSB = False
CompressedData = False
TransformMatrix = 1 0 0 0 1 0 0 0 1
Offset = {x} {y} {z}
ElementSpacing = {dx} {dy} {dz:g}
DimSize = {first.Columns} {first.Rows} {len(slices)}
ElementType = MET_SHORT
ElementDataFile = LOCAL
'''
# All slices: signed 16-bit little-endian, slope=1, intercept=-1024 HU.
sv = array('h', b''.join(s.PixelData for s in slices))
if sys.byteorder != 'little':
    sv.byteswap()
hu = array('h', (value - 1024 for value in sv))
if sys.byteorder != 'little':
    hu.byteswap()
result = header.encode('ascii') + hu.tobytes()
digest = sha256(result).hexdigest()
if digest != '741bdd31364ce15aadad9b9211f67d1971e6e115ac3f641e7a2d4e5532941504':
    raise SystemExit('Unexpected MHA; check Python/pydicom version')
output = local / 'ct.mha'
if output.exists():
    if sha256(output.read_bytes()).hexdigest() != digest:
        raise SystemExit('Refusing to overwrite a different ct.mha')
else:
    with output.open('xb') as out:
        out.write(result)
print('ct.mha SHA-256:', digest)
