package app.w3dev.fleet

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper

/** Readings waiting to be sent, kept on disk so nothing is lost offline. */
class PositionStore private constructor(context: Context) :
    SQLiteOpenHelper(context, "positions.db", null, 1) {

    data class Queued(val rowId: Long, val fix: Fix)

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE position (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                time INTEGER NOT NULL,
                latitude REAL NOT NULL,
                longitude REAL NOT NULL,
                altitude REAL,
                speed REAL,
                bearing REAL,
                accuracy REAL,
                battery INTEGER,
                charging INTEGER
            )
            """.trimIndent(),
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    @Synchronized
    fun add(fix: Fix) {
        val db = writableDatabase
        db.insert("position", null, ContentValues().apply {
            put("time", fix.time)
            put("latitude", fix.latitude)
            put("longitude", fix.longitude)
            fix.altitude?.let { put("altitude", it) }
            fix.speedMetersPerSecond?.let { put("speed", it) }
            fix.bearing?.let { put("bearing", it) }
            fix.accuracy?.let { put("accuracy", it) }
            fix.battery?.let { put("battery", it) }
            fix.charging?.let { put("charging", if (it) 1 else 0) }
        })
        // Keep the newest MAX_QUEUED readings.
        db.execSQL(
            "DELETE FROM position WHERE id NOT IN (SELECT id FROM position ORDER BY id DESC LIMIT $MAX_QUEUED)",
        )
    }

    @Synchronized
    fun oldest(limit: Int): List<Queued> {
        val result = mutableListOf<Queued>()
        readableDatabase.rawQuery(
            "SELECT id, time, latitude, longitude, altitude, speed, bearing, accuracy, battery, charging " +
                "FROM position ORDER BY id LIMIT ?",
            arrayOf(limit.toString()),
        ).use { c ->
            while (c.moveToNext()) {
                result += Queued(
                    rowId = c.getLong(0),
                    fix = Fix(
                        time = c.getLong(1),
                        latitude = c.getDouble(2),
                        longitude = c.getDouble(3),
                        altitude = if (c.isNull(4)) null else c.getDouble(4),
                        speedMetersPerSecond = if (c.isNull(5)) null else c.getFloat(5),
                        bearing = if (c.isNull(6)) null else c.getFloat(6),
                        accuracy = if (c.isNull(7)) null else c.getFloat(7),
                        battery = if (c.isNull(8)) null else c.getInt(8),
                        charging = if (c.isNull(9)) null else c.getInt(9) == 1,
                    ),
                )
            }
        }
        return result
    }

    @Synchronized
    fun remove(rowId: Long) {
        writableDatabase.delete("position", "id = ?", arrayOf(rowId.toString()))
    }

    @Synchronized
    fun count(): Long = readableDatabase.compileStatement("SELECT COUNT(*) FROM position").simpleQueryForLong()

    companion object {
        const val MAX_QUEUED = 10_000

        @Volatile private var instance: PositionStore? = null

        /** One shared store per process, so the screen and the service use the same connection. */
        fun get(context: Context): PositionStore =
            instance ?: synchronized(this) {
                instance ?: PositionStore(context.applicationContext).also { instance = it }
            }
    }
}
