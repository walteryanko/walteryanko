"""Recria os ZIPs a partir de uma lista explícita de arquivos públicos."""
from pathlib import Path
import zipfile
root = Path(__file__).resolve().parent
out = root.parent / "downloads"
out.mkdir(exist_ok=True)
for project in ("pcm-audio", "pcm-score", "ycs-daw"):
    directory = root / project
    with zipfile.ZipFile(out / (project + ".zip"), "w") as z:
        for name in (directory/"ARQUIVOS.txt").read_text().splitlines() + ["ARQUIVOS.txt"]:
            if Path(name).is_absolute() or ".." in Path(name).parts:
                raise ValueError(name)
            file = directory/name
            if file.is_symlink() or not file.resolve().is_relative_to(directory):
                raise ValueError(name)
            info = zipfile.ZipInfo(project + "/" + name, (2026,12,6,0,0,0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            z.writestr(info, file.read_bytes())
