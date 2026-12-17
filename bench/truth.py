"""Ground truth for bench/tasks.jsonl, computed without calq.

Time zones use Python's zoneinfo; Orthodox Easter uses dateutil; rates come straight
from the NBU API. `python3 bench/run.py --verify-truth` checks every task's stored
answer against these functions.
"""

import calendar
import json
import math
import urllib.request
from datetime import date, datetime, timedelta
from decimal import ROUND_HALF_UP, Decimal
from fractions import Fraction
from functools import lru_cache
from zoneinfo import ZoneInfo

from dateutil.easter import EASTER_ORTHODOX, easter

UTC = ZoneInfo("UTC")


def local(s, zone):
    return datetime.strptime(s, "%Y-%m-%d %H:%M").replace(tzinfo=ZoneInfo(zone))


def conv(s, src, dst, fmt="%H:%M"):
    return local(s, src).astimezone(ZoneInfo(dst)).strftime(fmt)


def utc(s):
    return datetime.strptime(s, "%Y-%m-%d %H:%M").replace(tzinfo=UTC)


def day_hours(d, zone):
    # Aware subtraction with one tzinfo ignores offsets in Python, so go through UTC.
    a = datetime(d.year, d.month, d.day, tzinfo=ZoneInfo(zone)).astimezone(UTC)
    n = d + timedelta(days=1)
    b = datetime(n.year, n.month, n.day, tzinfo=ZoneInfo(zone)).astimezone(UTC)
    return fmt_num(Decimal((b - a).total_seconds()) / 3600)


def add_months(d, n):
    m = d.month - 1 + n
    y, m = d.year + m // 12, m % 12 + 1
    return date(y, m, min(d.day, calendar.monthrange(y, m)[1])).isoformat()


def fmt_num(x, dp=None):
    x = Decimal(x)
    if dp is not None:
        x = x.quantize(Decimal(1).scaleb(-dp), rounding=ROUND_HALF_UP)
        return f"{x:.{dp}f}"
    s = format(x.normalize(), "f")
    return s


# --- Ukraine -------------------------------------------------------------

MARTIAL_LAW_FROM = date(2022, 2, 24)


def weekdays(a, b):
    """Mon-Fri between a and b inclusive: the UA rule under martial law."""
    return sum(1 for i in range((b - a).days + 1) if (a + timedelta(i)).weekday() < 5)


def peacetime_days_off(year):
    """Labour Code art. 73 holidays; one on a weekend gives the next free weekday off."""
    e = easter(year, EASTER_ORTHODOX)
    hol = sorted(
        [date(year, m, d) for m, d in [(1, 1), (3, 8), (5, 1), (5, 8), (6, 28), (7, 15), (8, 24), (10, 1), (12, 25)]]
        + [e, e + timedelta(49)]
    )
    off = set()
    for h in hol:
        if h.weekday() < 5 and h not in off:
            off.add(h)
        else:
            d = h + timedelta(1)
            while d.weekday() >= 5 or d in off or d in hol:
                d += timedelta(1)
            off.add(d)
    return off


def peacetime_workdays(a, b):
    off = set()
    for y in range(a.year, b.year + 1):
        off |= peacetime_days_off(y)
    return sum(
        1
        for i in range((b - a).days + 1)
        if (a + timedelta(i)).weekday() < 5 and (a + timedelta(i)) not in off
    )


def add_weekdays(d, n):
    while n:
        d += timedelta(1)
        if d.weekday() < 5:
            n -= 1
    return d.isoformat()


def month_range(y, m):
    return date(y, m, 1), date(y, m, calendar.monthrange(y, m)[1])


# --- Money ---------------------------------------------------------------


@lru_cache(maxsize=None)
def nbu(cur, d):
    url = (
        "https://bank.gov.ua/NBUStatService/v1/statdirectory/exchange"
        f"?valcode={cur}&date={d.replace('-', '')}&json"
    )
    req = urllib.request.Request(url, headers={"User-Agent": "calq-bench-truth"})
    with urllib.request.urlopen(req, timeout=20) as r:
        rows = json.loads(r.read().decode(), parse_float=Decimal)
    return Decimal(rows[0]["rate"])


def money(amount, cur_from, cur_to, d):
    a = Decimal(amount)
    uah = a if cur_from == "UAH" else a * nbu(cur_from, d)
    out = uah if cur_to == "UAH" else uah / nbu(cur_to, d)
    return fmt_num(out, 2)


# --- science helpers ------------------------------------------------------


def sine_integral(x):
    """Si(x) from its Taylor series, summed exactly in fractions."""
    x = Fraction(x)
    total, n, fact = Fraction(0), 0, 1
    while True:
        term = Fraction((-1) ** n) * x ** (2 * n + 1) / ((2 * n + 1) * fact)
        total += term
        if abs(term) < Fraction(1, 10**30):
            return Decimal(total.numerator) / Decimal(total.denominator)
        n += 1
        fact *= (2 * n) * (2 * n + 1)


def bisect(f, lo, hi):
    for _ in range(200):
        mid = (lo + hi) / 2
        if (f(lo) < 0) == (f(mid) < 0):
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def damped(t):
    """y'' + 0.5y' + 4y = 0, y(0) = 1, y'(0) = 0, in closed form."""
    w = math.sqrt(4 - 0.25**2)
    return math.exp(-0.25 * t) * (math.cos(w * t) + 0.25 / w * math.sin(w * t))


def pendulum(t_end, steps=200_000):
    """theta'' = -sin(theta), theta(0) = 1, theta'(0) = 0: classic RK4, fixed step."""
    h = t_end / steps
    th, om = 1.0, 0.0
    for _ in range(steps):
        k1 = (om, -math.sin(th))
        k2 = (om + h / 2 * k1[1], -math.sin(th + h / 2 * k1[0]))
        k3 = (om + h / 2 * k2[1], -math.sin(th + h / 2 * k2[0]))
        k4 = (om + h * k3[1], -math.sin(th + h * k3[0]))
        th += h / 6 * (k1[0] + 2 * k2[0] + 2 * k3[0] + k4[0])
        om += h / 6 * (k1[1] + 2 * k2[1] + 2 * k3[1] + k4[1])
    return th


# --- Tasks ---------------------------------------------------------------

D = Decimal
TRUTH = {
    # dst
    "dst-01": lambda: conv("2026-03-29 18:30", "Europe/Kyiv", "UTC"),
    "dst-02": lambda: utc("2026-03-29 00:30").astimezone(ZoneInfo("Europe/Kyiv")).strftime("%H:%M"),
    "dst-03": lambda: utc("2026-03-29 01:30").astimezone(ZoneInfo("Europe/Kyiv")).strftime("%H:%M"),
    "dst-04": lambda: utc("2026-10-25 00:30").astimezone(ZoneInfo("Europe/Kyiv")).strftime("%H:%M"),
    "dst-05": lambda: utc("2026-10-25 01:30").astimezone(ZoneInfo("Europe/Kyiv")).strftime("%H:%M"),
    "dst-06": lambda: conv("2026-03-09 09:00", "America/New_York", "Europe/London"),
    "dst-07": lambda: conv("2026-03-30 09:00", "America/New_York", "Europe/London"),
    "dst-08": lambda: conv("2026-10-28 17:00", "Europe/London", "America/New_York"),
    "dst-09": lambda: day_hours(date(2026, 3, 29), "Europe/Kyiv"),
    "dst-10": lambda: day_hours(date(2026, 10, 25), "Europe/London"),
    "dst-11": lambda: fmt_num(
        D((local("2026-03-29 03:00", "America/New_York").astimezone(UTC)
           - local("2026-03-28 22:00", "Europe/Kyiv").astimezone(UTC)).total_seconds()) / 3600
    ),
    "dst-12": lambda: (local("2026-11-01 00:30", "America/New_York").astimezone(UTC) + timedelta(hours=3))
    .astimezone(ZoneInfo("America/New_York")).strftime("%H:%M"),
    # zones
    "zones-01": lambda: conv("2026-07-15 14:00", "Asia/Tokyo", "Europe/Kyiv"),
    "zones-02": lambda: conv("2026-01-20 10:00", "America/Los_Angeles", "Europe/Kyiv"),
    "zones-03": lambda: conv("2026-05-05 09:30", "Asia/Kolkata", "Europe/London"),
    "zones-04": lambda: conv("2026-01-10 18:00", "Australia/Sydney", "America/New_York", "%Y-%m-%d %H:%M"),
    "zones-05": lambda: conv("2026-06-30 23:30", "Europe/Kyiv", "Asia/Tokyo", "%Y-%m-%d %H:%M"),
    "zones-06": lambda: conv("2026-02-01 12:00", "Asia/Kathmandu", "UTC"),
    "zones-07": lambda: conv("2026-12-01 08:00", "America/Sao_Paulo", "Europe/Kyiv"),
    "zones-08": lambda: conv("2026-04-05 16:00", "Pacific/Auckland", "Europe/London", "%Y-%m-%d %H:%M"),
    # months
    "months-01": lambda: add_months(date(2026, 1, 31), 1),
    "months-02": lambda: add_months(date(2024, 1, 31), 1),
    "months-03": lambda: add_months(date(2024, 2, 29), 12),
    "months-04": lambda: add_months(date(2026, 3, 31), -1),
    "months-05": lambda: add_months(date(2026, 8, 31), 6),
    "months-06": lambda: add_months(date(2025, 10, 31), 4),
    "months-07": lambda: date(2100, 2, calendar.monthrange(2100, 2)[1]).isoformat(),
    "months-08": lambda: add_months(date(2026, 5, 31), 1),
    # intervals
    "intervals-01": lambda: str((date(2026, 6, 1) - date(2026, 3, 15)).days),
    "intervals-02": lambda: str((date(2026, 12, 31) - date(2024, 1, 1)).days),
    "intervals-03": lambda: calendar.day_name[date(2027, 1, 1).weekday()],
    "intervals-04": lambda: calendar.day_name[date(2026, 12, 25).weekday()],
    "intervals-05": lambda: "{} weeks {} day{}".format(
        *divmod((date(2026, 6, 1) - date(2026, 3, 15)).days, 7),
        "" if (date(2026, 6, 1) - date(2026, 3, 15)).days % 7 == 1 else "s",
    ),
    "intervals-06": lambda: (date(2026, 12, 15) + timedelta(1000)).isoformat(),
    # workdays (UA under martial law: weekends only; UA peacetime calendar where stated)
    "workdays-01": lambda: str(weekdays(*month_range(2026, 3))),
    "workdays-02": lambda: str(weekdays(*month_range(2026, 5))),
    "workdays-03": lambda: str(weekdays(*month_range(2026, 6))),
    "workdays-04": lambda: "yes" if date(2026, 8, 24).weekday() < 5 else "no",
    "workdays-05": lambda: str(weekdays(date(2026, 12, 20), date(2026, 12, 31))),
    "workdays-06": lambda: str(peacetime_workdays(*month_range(2027, 5))),
    "workdays-07": lambda: add_weekdays(date(2026, 11, 27), 10),
    "workdays-08": lambda: str(weekdays(date(2025, 1, 1), date(2025, 12, 31))),
    # money (NBU official rates)
    "money-01": lambda: money("100", "USD", "UAH", "2026-03-01"),
    "money-02": lambda: money("2500", "EUR", "UAH", "2025-12-31"),
    "money-03": lambda: money("15000", "UAH", "USD", "2026-06-15"),
    "money-04": lambda: money("1200", "PLN", "UAH", "2026-09-01"),
    "money-05": lambda: money("999.99", "GBP", "UAH", "2026-01-15"),
    "money-06": lambda: money("500", "USD", "EUR", "2026-04-10"),
    "money-07": lambda: money(D(3) * D(420), "UAH", "USD", "2026-10-01"),
    "money-08": lambda: money("2000", "USD", "UAH", "2026-02-27"),
    "money-09": lambda: money("10000", "JPY", "UAH", "2026-07-07"),
    "money-10": lambda: money("75000", "UAH", "EUR", "2026-11-30"),
    # units
    "units-01": lambda: fmt_num(D(150) / 2 * 1000 / D("1609.344"), 2),
    "units-02": lambda: fmt_num(D("1.5") * 10**9 * 8 / (20 * 10**6) / 60),
    "units-03": lambda: fmt_num((D(72) - 32) * 5 / 9, 2),
    "units-04": lambda: fmt_num(D(5) * D("12.50"), 2),
    "units-05": lambda: fmt_num(D("3.5") * 2**30 / 10**6, 2),
    "units-06": lambda: fmt_num(D(100) * 1000 / 3600, 4),
    "units-07": lambda: fmt_num(D("2.5") * D("4046.8564224"), 2),
    "units-08": lambda: fmt_num(D("26.2") * D("1.609344") * D("5.5"), 1),
    # science (closed forms, exact series, or an independent fixed-step solver)
    "sci-01": lambda: fmt_num(math.log(1234.5678), 8),
    "sci-02": lambda: fmt_num(7.3 ** 2.41, 6),
    "sci-03": lambda: fmt_num(math.log10(0.000732), 8),
    "sci-04": lambda: fmt_num(math.degrees(math.atan2(7, -3)), 6),
    "sci-05": lambda: str(math.comb(30, 13)),
    "sci-06": lambda: fmt_num(1.7 ** 1.7 * (math.log(1.7) + 1), 8),
    "sci-07": lambda: fmt_num(math.sqrt(math.pi) / 2 * math.erf(1.5), 10),
    "sci-08": lambda: fmt_num(sine_integral(10), 10),
    "sci-09": lambda: fmt_num(math.pi / (2 * math.sqrt(2)), 10),
    "sci-10": lambda: fmt_num(bisect(lambda x: math.exp(x) - 3 * x, 0, 1), 10),
    "sci-11": lambda: fmt_num(math.exp(-2.25), 10),
    "sci-12": lambda: fmt_num(damped(2), 8),
    "sci-13": lambda: fmt_num(1 / (1 + 9 * math.exp(-3)), 10),
    "sci-14": lambda: fmt_num(pendulum(5), 8),
    "sci-15": lambda: "no",   # y' = 2e^(2t) + 1, but 2y - 1 = 2e^(2t) + 2t - 1
    "sci-16": lambda: "yes",  # y' + y = -Ce^(-t) + 1 + Ce^(-t) + t - 1 = t
}

