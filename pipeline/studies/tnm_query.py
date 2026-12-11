"""List USGS TNM products over a bbox: python -I tnm_query.py "<dataset>" "W,S,E,N"."""
import json
import sys
import urllib.parse
import urllib.request

ds, bbox = sys.argv[1], sys.argv[2]
q = urllib.parse.urlencode({"datasets": ds, "bbox": bbox, "max": 200, "outputFormat": "JSON"})
d = json.load(urllib.request.urlopen("https://tnmaccess.nationalmap.gov/api/v1/products?" + q, timeout=60))
print(d.get("total"))
for item in d["items"]:
    print(item["title"][:80], item.get("publicationDate"), item["sizeInBytes"], item["downloadURL"])
