# Test vectors

Made once by throwaway Java programs that called Traccar's own classes, with UTC as the time zone.

`calendars.jsonl` holds one calendar per line: its iCalendar text and what Traccar's `Calendar.findPeriods`
answered for a number of moments, as start and end in seconds. `checks` is absent where Traccar could not read
the calendar. The calendars cover single events, all-day events, time zones, exceptions and every part of
recurrence rules, partly at random.

`models.jsonl` holds one object per line as Traccar's `ObjectMapper` writes it, first with default values and
then with fields set.

`tracks.jsonl` holds one random track per line: settings, a device with what is linked to it, and 40 positions.
Each step has the position as it came in, and what Traccar's position and event handlers made of it: whether it
was filtered, the finished position, the events and the hidden trip and overspeed columns of the device. The
file is a selection out of 600 such tracks that covers every setting and event type. All 600 gave equal results
when this was written.
