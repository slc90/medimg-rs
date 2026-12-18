"""Optional independent DICOM/MHA check with SimpleITK 2.6.0, no pydicom."""
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import SimpleITK as sitk

local = Path('datasets/local')
with TemporaryDirectory(dir=local) as tmp, ZipFile(local / 'rider-ct.zip') as zipfile:
    parts = [p for p in zipfile.infolist() if p.filename.lower().endswith('.dcm')]
    if len(parts) != 49 or sum(p.file_size for p in parts) != 25_808_298:
        raise SystemExit('Unexpected input')
    for i, part in enumerate(parts):
        (Path(tmp) / f'{i}.dcm').write_bytes(zipfile.read(part))
    reader = sitk.ImageSeriesReader()
    reader.SetFileNames(reader.GetGDCMSeriesFileNames(tmp))
    original = reader.Execute()
converted = sitk.ReadImage(str(local / 'ct.mha'))
print(sitk.Version())
for key in ['GetSize', 'GetSpacing', 'GetOrigin', 'GetDirection']:
    value = getattr(original, key)()
    print(key, value)
    if value != getattr(converted, key)():
        raise SystemExit('Mismatch: ' + key)
print('DICOM -> MHA:', original.GetPixelIDTypeAsString(), converted.GetPixelIDTypeAsString())
if converted.GetPixelID() != sitk.sitkInt16 or original.GetNumberOfComponentsPerPixel() != 1:
    raise SystemExit('Wrong pixel type')
info = sitk.MinimumMaximumImageFilter()
info.Execute(sitk.Cast(original, sitk.sitkInt32) - sitk.Cast(converted, sitk.sitkInt32))
print('Difference min/max:', info.GetMinimum(), info.GetMaximum())
if info.GetMinimum() != 0 or info.GetMaximum() != 0:
    raise SystemExit('Pixel difference detected')
for point in [(100, 200, 13), (256, 256, 24), (31, 303, 36)]:
    print(point, original[point], original.TransformIndexToPhysicalPoint(point))
stats = sitk.StatisticsImageFilter()
stats.Execute(original >= 300)
print('>= 300:', int(stats.GetSum()))
for p in [(100.25, 200.5, 13.75), (256.5, 256.5, 24.5), (31.25, 303.5, 36.75)]:
    print(p, original.EvaluateAtContinuousIndex(p, sitk.sitkLinear))
