import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

private const val ROWS = 6_000
private fun argument(args: Array<String>,name:String,default:String):String {
    val index=args.indexOf(name)
    return if(index>=0 && index+1<args.size) args[index+1] else default
}
private data class Workload(val scenario:String,val warmupSeconds:Long,val durationSeconds:Long) {
    companion object { fun parse(args:Array<String>):Workload {
        val scenario=argument(args,"--benchmark-scenario","idle")
        require(scenario in setOf("scroll","idle"))
        return Workload(scenario, argument(args,"--benchmark-warmup-seconds","2").toLong(),
            argument(args,"--benchmark-duration-seconds","8").toLong())
    }}
}
private fun result(workload:Workload,frames:List<Long>) {
    println("{\"type\":\"result\",\"frames_ns\":${frames.joinToString(prefix="[",postfix="]")},"+
        "\"app_metrics\":{\"adapter\":\"compose-desktop\",\"window_physical_px\":[1280,800],"+
        "\"list_items\":${if(workload.scenario=="scroll") ROWS else 0}}}")
    System.out.flush()
}
@Composable
private fun BenchmarkScreen(workload:Workload,finish:()->Unit) {
    val density=LocalDensity.current.density
    val fontScale=LocalDensity.current.fontScale
    val rowHeight=(24f/density).dp
    val listState=rememberLazyListState()
    LaunchedEffect(workload) {
        delay(workload.warmupSeconds*1000)
        println("{\"type\":\"ready\",\"framework\":\"compose\",\"scenario\":\"${workload.scenario}\"}")
        System.out.flush()
        if(workload.scenario=="idle") {delay(workload.durationSeconds*1000);result(workload,emptyList());finish();return@LaunchedEffect}
        val started=System.nanoTime()
        val durationNs=workload.durationSeconds*1_000_000_000L
        val frames=ArrayList<Long>()
        var previous=0L
        while(System.nanoTime()-started<durationNs) {
            val frame=withFrameNanos{it}
            if(previous!=0L) frames.add(frame-previous)
            previous=frame
            val offset=((System.nanoTime()-started)/1_000_000_000.0*72.0).roundToInt() % (ROWS*24-800)
            listState.scrollToItem(offset/24,offset%24)
        }
        result(workload,frames)
        finish()
    }
    when(workload.scenario) {
        "idle"->Box(Modifier.fillMaxSize().background(Color.White))
        else->LazyColumn(Modifier.fillMaxSize().background(Color.White),state=listState){
            items(ROWS,key={it}){index->Text(
                text="Row %04d | item %08x".format(index,(index.toLong()*2_654_435_761L) and 0xffff_ffffL),
                modifier=Modifier.fillMaxWidth().height(rowHeight),color=Color(0xFF222222),
                fontSize=(14f/density/fontScale).sp)}
        }
    }
}
fun main(args:Array<String>){
    val workload=Workload.parse(args)
    application{
        val density=java.awt.Toolkit.getDefaultToolkit().screenResolution.toFloat()/96f
        val state=rememberWindowState(size=DpSize((1280f/density).dp,(800f/density).dp))
        Window(onCloseRequest=::exitApplication,title="UI Framework Benchmark - Compose",state=state){
            BenchmarkScreen(workload,::exitApplication)
        }
    }
}