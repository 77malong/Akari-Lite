// Test oracle only. Run via the existing Lite dev toolchain. No JS ships with Native.
import {readFileSync,readdirSync,writeFileSync} from 'node:fs'
import {analyzeGames} from '../../源码/src/shared/data-adapter/analysis/player/index.ts'
const dir='tests/fixtures/match-history/'
const read=path=>JSON.parse(readFileSync(dir+path,'utf8'))
const rows=[]
function add(file,players,slot,time){
 const puuid=players[0].participantIdentities[slot].player?.puuid
 if(!puuid)return
 const a=analyzeGames(players.map(data=>({gameId:data.gameId,summary:{data,source:'lcu',gameId:data.gameId},
 ...(time?{details:{data:time,source:'lcu',gameId:data.gameId}}:{})})),puuid)
 if(!a)return
 const j=a.jungle
 rows.push({file,slot,n:a.count,wr:a.summary.winRate,kda:a.summary.avgKda,kp:a.summary.avgKillParticipation,score:a.akariScore.total,
 tags:{flash:[a.spells.flashOnD,a.spells.flashOnF],cs:a.summary.avgCsPerMinute,
   solo:a.summary.avgSoloKills,pings:a.summary.avgEnemyMissingPings,vision:a.summary.avgVisionScore,
   conversion:a.summary.avgDamageGoldEfficiency,efficiency:a.summary.avgKillDamageEfficiency,
   early:a.details?.avgEarlyDeathsWithEnemyJunglerInvolved??null,streak:a.winLoss.all.winningStreak-a.winLoss.all.losingStreak,
   shares:[a.summary.avgChampionDamagePercentageOfTeam,a.summary.avgDamageTakenPercentageOfTeam,a.summary.avgGoldPercentageOfTeam,a.summary.avgCsPercentageOfTeam],
   parts:['kdaScore','winRateScore','dmgScore','dmgTakenScore','healingScore','csScore','goldScore','participationScore','visionScore'].map(k=>a.akariScore[k])},
 jungle:j?{zones:[j.topZoneWeightSum,j.midZoneWeightSum,j.botZoneWeightSum],ganks:[j.totalTopGanks,j.totalMidGanks,j.totalBotGanks],
 first:[j.earlyGank.level3GankCount,j.earlyGank.level4GankCount],camp:j.firstClearCamp,drake:j.objectives.firstDragonRate,
 obj:[j.objectives.avgDragons,j.objectives.avgVoidgrubs,j.objectives.avgHeralds,j.objectives.avgBarons],
 at:j.objectives.avgFirstDragonTime,points:j.minutePositions.length}:null})
}
add('current-summoner-matches.json',read('current-summoner-matches.json').games.games,0,null)
for(const file of readdirSync(dir+'games').filter(x=>x.endsWith('.json'))){
 const g=read('games/'+file)
 let detail
 try{detail=read('timelines/'+file)}catch{}
 for(let i=0;i<g.participantIdentities.length;i++)add(file,[g],i,detail)
}
writeFileSync('tests/reference.json',JSON.stringify(rows,null,1))
const gs=read('current-summoner-matches.json').games.games
const who=gs[0].participantIdentities[0].player.puuid
const ns=[]
for(let i=0;i<241;i++){
 const start=process.hrtime.bigint()
 const summary=analyzeGames(gs.map(data=>({gameId:data.gameId,summary:{data,source:'lcu',gameId:data.gameId}})),who)
 const nanos=Number(process.hrtime.bigint()-start)
 if(summary.count!==50||!Number.isFinite(summary.akariScore.total))throw Error('no data')
 if(i>=40)ns.push(nanos)
}
ns.sort((a,b)=>a-b)
console.log('V6 50 matches 201 runs median_ns='+ns[100]+' p95_ns='+ns[190])
console.log(rows.length,rows[0],rows.filter(r=>r.jungle).length,rows.find(r=>r.jungle))
