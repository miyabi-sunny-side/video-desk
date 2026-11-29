package dev.miyabisun.videodesk

import org.json.JSONObject

/** Pure JSON decoder for video-desk's HTTP API responses. */
object JsonCodec {
    fun parseInfo(raw: String): DeskInfo {
        val o = JSONObject(raw)
        val presets = mutableListOf<UpscalePreset>()
        o.optJSONArray("upscale_presets")?.let { arr ->
            for (i in 0 until arr.length()) {
                val item = arr.optJSONObject(i) ?: continue
                presets += UpscalePreset(
                    name = item.optString("name", ""),
                    kind = item.optString("kind", "seedvr2"),
                )
            }
        }
        val models = mutableListOf<VideoModel>()
        o.optJSONArray("models")?.let { arr ->
            for (i in 0 until arr.length()) {
                val item = arr.optJSONObject(i) ?: continue
                models += parseVideoModel(item)
            }
        }
        val imageModels = mutableListOf<ImageModel>()
        o.optJSONArray("image_models")?.let { arr ->
            for (i in 0 until arr.length()) {
                val item = arr.optJSONObject(i) ?: continue
                imageModels += parseImageModel(item)
            }
        }
        val seconds = mutableListOf<Int>()
        o.optJSONArray("seconds")?.let { arr ->
            for (i in 0 until arr.length()) {
                val s = arr.optInt(i, -1)
                if (s > 0) seconds += s
            }
        }
        return DeskInfo(
            version = o.optString("version", ""),
            fps = o.optInt("fps", 24),
            videoMegapixels = o.optDouble("video_megapixels", 0.4),
            upscale = o.optBoolean("upscale", false),
            upscalePresets = presets,
            defaultRoughUpscale = o.optNullableString("default_rough_upscale"),
            defaultCutUpscale = o.optNullableString("default_cut_upscale"),
            models = models,
            imageModels = imageModels,
            seconds = if (seconds.isNotEmpty()) seconds else listOf(1, 3, 5, 8),
            defaultSeconds = o.optInt("default_seconds", 5),
        )
    }

    fun parseLabels(raw: String): List<Label> {
        val arr = JSONObject(raw).getJSONArray("labels")
        val out = ArrayList<Label>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            out += Label(
                id = o.optString("id", ""),
                name = o.optString("name", ""),
                r18 = o.optBoolean("r18", false),
                jobs = o.optInt("jobs", 0),
                videos = o.optInt("videos", 0),
            )
        }
        return out
    }

    fun parseJobs(raw: String): List<Job> {
        val arr = JSONObject(raw).getJSONArray("jobs")
        val out = ArrayList<Job>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            out += parseJob(o)
        }
        return out
    }

    fun parseJob(raw: String): Job = parseJob(JSONObject(raw))

    fun parseHolding(raw: String): Holding {
        val o = JSONObject(raw)
        return Holding(
            held = o.optBoolean("held", false),
            making = o.optInt("making", 0),
            queued = o.optInt("queued", 0),
            idle = o.optBoolean("idle", true),
        )
    }

    private fun parseJob(o: JSONObject): Job {
        val takesArr = o.optJSONArray("takes")
        val takes = mutableListOf<Take>()
        if (takesArr != null) {
            for (i in 0 until takesArr.length()) {
                val t = takesArr.optJSONObject(i) ?: continue
                takes += parseTake(t)
            }
        }
        val between = o.optJSONArray("between")?.let { arr ->
            if (arr.length() >= 2) arr.optString(0) to arr.optString(1) else null
        }
        val picsObj = o.optJSONObject("pictures")
        val pictures = if (picsObj != null) {
            JobPictures(
                first = parsePicture(picsObj.optJSONObject("first")),
                last = parsePicture(picsObj.optJSONObject("last")),
                base = parsePicture(picsObj.optJSONObject("base")),
                refs = parsePictureList(picsObj.optJSONArray("refs")),
            )
        } else {
            JobPictures()
        }
        val steps = mutableListOf<JobStep>()
        o.optJSONArray("steps")?.let { arr ->
            for (i in 0 until arr.length()) {
                val st = arr.optJSONObject(i) ?: continue
                steps += JobStep(
                    instruction = st.optString("instruction", ""),
                    refs = parsePictureList(st.optJSONArray("refs")),
                )
            }
        }
        return Job(
            id = o.optString("id", ""),
            createdUnix = o.optLong("created_unix", 0L),
            instruction = o.optString("instruction", ""),
            setting = o.optNullableString("setting"),
            seconds = o.optInt("seconds", 0),
            shape = o.optString("shape", "wide"),
            kind = if (o.optString("kind") == "still") Kind.STILL else Kind.VIDEO,
            label = o.optString("label", "default"),
            phase = parsePhase(o.optString("phase", "queued")),
            takes = takes,
            chosen = o.optNullableInt("chosen"),
            using = o.optNullableInt("using"),
            take = o.optInt("take", takes.lastOrNull()?.n ?: 1),
            lastTake = o.optInt("last_take", takes.maxOfOrNull { it.n } ?: 1),
            milestone = o.optBoolean("milestone", false),
            cut = o.optBoolean("cut", false),
            archived = o.optBoolean("archived", false),
            hasTemplates = (o.optJSONArray("templates")?.length() ?: 0) > 0,
            between = between,
            pictures = pictures,
            steps = steps,
        )
    }

    private fun parseTake(o: JSONObject): Take = Take(
        n = o.optInt("n", 1),
        seed = o.optLong("seed", 0L),
        phase = parsePhase(o.optString("phase", "queued")),
        video = o.optNullableString("video"),
        failure = o.optJSONObject("failure")?.let { f ->
            Failure(f.optString("at", ""), f.optString("message", ""))
        },
        stopping = o.optBoolean("stopping", false),
        discard = o.optBoolean("discard", false),
        model = o.optJSONObject("model")?.let(::parseVideoModel),
        imageModel = o.optJSONObject("image_model")?.let(::parseImageModel),
        sampleSteps = o.optNullableInt("sample_steps"),
        megapixels = o.optNullableDouble("megapixels"),
        upscaledFrom = o.optNullableInt("upscaled_from"),
        upscale = o.optBoolean("upscale", false),
        upscaleMegapixels = o.optNullableDouble("upscale_megapixels"),
        upscalePreset = o.optNullableString("upscale_preset"),
        upscaling = o.optBoolean("upscaling", false),
    )

    private fun parseVideoModel(o: JSONObject) = VideoModel(
        name = o.optString("name", ""),
        unet = o.optString("unet", ""),
        steps = o.optInt("steps", 8),
        sampler = o.optString("sampler", ""),
        scheduler = o.optString("scheduler", ""),
    )

    private fun parseImageModel(o: JSONObject) = ImageModel(
        name = o.optString("name", ""),
        unet = o.optString("unet", ""),
        family = o.optString("family", ""),
    )

    private fun parsePicture(o: JSONObject?): Picture? = o?.let {
        val file = it.optString("file", "")
        if (file.isEmpty()) null else Picture(file, it.optInt("width", 0), it.optInt("height", 0))
    }

    private fun parsePictureList(arr: org.json.JSONArray?): List<Picture> {
        if (arr == null) return emptyList()
        val out = ArrayList<Picture>(arr.length())
        for (i in 0 until arr.length()) {
            parsePicture(arr.optJSONObject(i))?.let { out += it }
        }
        return out
    }

    private fun parsePhase(raw: String): Phase = when (raw) {
        "writing" -> Phase.WRITING
        "waiting" -> Phase.WAITING
        "generating" -> Phase.GENERATING
        "done" -> Phase.DONE
        "failed" -> Phase.FAILED
        "cancelled" -> Phase.CANCELLED
        else -> Phase.QUEUED
    }

    private fun JSONObject.optNullableString(key: String): String? =
        if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

    private fun JSONObject.optNullableInt(key: String): Int? =
        if (isNull(key)) null else optInt(key)

    private fun JSONObject.optNullableDouble(key: String): Double? =
        if (isNull(key)) null else optDouble(key).takeIf { !it.isNaN() }
}
