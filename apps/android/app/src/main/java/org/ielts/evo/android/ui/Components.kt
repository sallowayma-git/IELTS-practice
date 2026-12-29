package org.ielts.evo.android.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.ielts.evo.android.domain.ContentBlock
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

fun durationLabel(ms: Long): String {
    val seconds = ms / 1000
    return "%02d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60)
}
fun scoreLabel(value: Double): String = if (value % 1.0 == 0.0) value.toInt().toString() else value.toString()
fun dateLabel(value: String): String = DateTimeFormatter.ofPattern("MM月dd日 HH:mm")
    .withZone(ZoneId.systemDefault()).format(Instant.parse(value))

@Composable
fun RichBlock(block: ContentBlock, modifier: Modifier = Modifier, passage: Boolean = false) {
    val annotated = buildAnnotatedString {
        append(block.text)
        block.spans.forEach { span ->
            addStyle(SpanStyle(fontWeight = if (span.bold) FontWeight.SemiBold else null,
                fontStyle = if (span.italic) FontStyle.Italic else null), span.start, span.end)
        }
    }
    if (block.kind == "table_row") {
        OutlinedCard(modifier.fillMaxWidth().testTag("table-row"), shape = RoundedCornerShape(12.dp)) {
            Text(annotated, Modifier.padding(16.dp), color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.bodyLarge.copy(lineHeight = 29.sp))
        }
        return
    }
    Text(annotated, modifier, color = MaterialTheme.colorScheme.onSurface,
        style = if (block.kind == "heading") MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.SemiBold)
            else MaterialTheme.typography.bodyLarge.copy(fontFamily = if (passage) FontFamily.Serif else FontFamily.Default, lineHeight = 29.sp))
}

@Composable
fun Eyebrow(text: String) = Text(text, style = MaterialTheme.typography.labelMedium,
    color = MaterialTheme.colorScheme.primary, letterSpacing = 1.sp, fontWeight = FontWeight.Bold)

@Composable
fun Pill(text: String) {
    Surface(color = MaterialTheme.colorScheme.primaryContainer, shape = RoundedCornerShape(8.dp)) {
        Text(text, Modifier.padding(horizontal = 9.dp, vertical = 5.dp), style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onPrimaryContainer)
    }
}

@Composable
fun NavDrawing(screen: Screen) {
    val color = MaterialTheme.colorScheme.onSurface
    Canvas(Modifier.size(23.dp)) {
        val w = size.width; val h = size.height; val s = 1.7.dp.toPx()
        when (screen) {
            Screen.LIBRARY -> {
                drawRect(color, topLeft = Offset(w * .12f, h * .12f), size = androidx.compose.ui.geometry.Size(w * .76f, h * .76f), style = Stroke(s))
                drawLine(color, Offset(w * .5f, h * .12f), Offset(w * .5f, h * .88f), s)
            }
            Screen.HISTORY -> {
                drawCircle(color, radius = w * .39f, style = Stroke(s))
                drawLine(color, center, Offset(w * .5f, h * .23f), s)
                drawLine(color, center, Offset(w * .71f, h * .6f), s)
            }
            Screen.MISTAKES -> {
                drawRect(color, topLeft = Offset(w * .16f, h * .1f), size = androidx.compose.ui.geometry.Size(w * .68f, h * .8f), style = Stroke(s))
                drawLine(color, Offset(w * .3f, h * .5f), Offset(w * .45f, h * .65f), s)
                drawLine(color, Offset(w * .45f, h * .65f), Offset(w * .72f, h * .33f), s)
            }
            Screen.VOCABULARY -> {
                drawRect(color, topLeft = Offset(w * .15f, h * .1f), size = androidx.compose.ui.geometry.Size(w * .7f, h * .8f), style = Stroke(s))
                drawLine(color, Offset(w * .3f, h * .35f), Offset(w * .7f, h * .35f), s)
                drawLine(color, Offset(w * .3f, h * .55f), Offset(w * .6f, h * .55f), s)
            }
            else -> {
                for (i in 1..3) {
                    val y = h * i / 4
                    drawLine(color, Offset(w * .1f, y), Offset(w * .9f, y), s)
                    drawCircle(color, 2.dp.toPx(), Offset(w * (if (i == 2) .65f else .35f), y))
                }
            }
        }
    }
}
