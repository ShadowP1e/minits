import time

from minits import Db

db = Db("./py-demo-db")

labels = {
    "__name__": "cpu.usage",
    "host": "web1",
}

now = int(time.time() * 1000)

db.write(
    labels,
    [
        (now - 3000, 42.5),
        (now - 2000, 45.1),
        (now - 1000, 43.8),
        (now, 48.2),
    ],
)

points = db.query(labels, 0, now)

for timestamp, value in points:
    print(f"{timestamp}: {value}%")
