//! 离线样张：Discuz! 7.2 风格的 HTML 片段，用于不依赖网络的自测。

pub const BOARD_NAME: &str = "E-INK";

pub fn login_page() -> &'static str {
    r#"<!DOCTYPE html><html><head><meta charset="gbk"><title>登录 - 4D4Y</title></head>
<body>
<form method="post" action="logging.php?action=login&amp;loginsubmit=yes&amp;inajax=1">
<input type="hidden" name="formhash" value="8f3a2b1c"/>
<input type="hidden" name="referer" value="https://www.4d4y.com/forum/index.php"/>
<input type="hidden" name="sid" value="AbCd12"/>
<input type="text" name="username" value=""/>
<input type="password" name="password" value=""/>
<input type="text" name="answer" value=""/>
<select name="cookietime"><option value="2592000">一个月</option></select>
<input type="submit" name="loginsubmit" value="提交"/>
</form>
</body></html>"#
}

pub fn index_page() -> &'static str {
    r#"<!DOCTYPE html><html><head><meta charset="gbk"><title>4D4Y</title></head>
<body>
<div id="category_1">
<h2>掌上设备</h2>
<dl>
<dt><a href="forumdisplay.php?fid=6">E-INK</a></dt>
<dd>电子墨水设备讨论</dd>
<dt><a href="forumdisplay.php?fid=2">Geek Talks</a></dt>
<dd>极客闲聊</dd>
</dl>
</div>
<div id="category_2">
<h2>生活</h2>
<dl>
<dt><a href="forumdisplay.php?fid=14">Lifestyle</a></dt>
<dd>生活方式</dd>
</dl>
</div>
</body></html>"#
}

pub fn forumdisplay_page() -> &'static str {
    r#"<!DOCTYPE html><html><head><meta charset="gbk"><title>E-INK - 4D4Y</title></head>
<body>
<table>
<tbody id="stickthread_9001">
<tr>
<td class="icon"><img src="images/digest.gif" alt="精华"/></td>
<td class="subject"><span id="thread_9001"><a href="viewthread.php?tid=9001&amp;extra=page%3D1" class="xst">精华：墨水屏选购指南</a></span></td>
<td class="author"><cite><a href="space.php?uid=11">alice</a></cite></td>
<td class="num">128</td>
<td class="num">2048</td>
<td class="lastpost"><em><a href="redirect.php?tid=9001">2026-12-01 21:10</a></em></td>
</tr>
</tbody>
<tbody id="normalthread_9002">
<tr>
<td class="icon"></td>
<td class="subject"><span id="thread_9002"><a href="viewthread.php?tid=9002&amp;extra=page%3D1" class="xst">大家用什么阅读器看 PDF</a></span></td>
<td class="author"><cite><a href="space.php?uid=12">bob</a></cite></td>
<td class="num">36</td>
<td class="num">880</td>
<td class="lastpost"><em><a href="redirect.php?tid=9002">2026-12-02 08:30</a></em></td>
</tr>
</tbody>
<tbody id="normalthread_9003">
<tr>
<td class="icon"></td>
<td class="subject"><span id="thread_9003"><a href="viewthread.php?tid=9003&amp;extra=page%3D1" class="xst">Boox 固件升级踩坑记录</a></span></td>
<td class="author"><cite><a href="space.php?uid=13">carol</a></cite></td>
<td class="num">12</td>
<td class="num">301</td>
<td class="lastpost"><em><a href="redirect.php?tid=9003">2026-12-02 09:05</a></em></td>
</tr>
</tbody>
</table>
<div class="pages"><a href="forumdisplay.php?fid=6&amp;page=2">2</a><a href="forumdisplay.php?fid=6&amp;page=3">3</a></div>
</body></html>"#
}

pub fn viewthread_page() -> &'static str {
    r#"<!DOCTYPE html><html><head><meta charset="gbk"><title>大家用什么阅读器看 PDF - E-INK - 4D4Y</title></head>
<body>
<h1>大家用什么阅读器看 PDF</h1>
<div id="post_100001">
<div class="postauthor">
<div class="avatar"><img src="https://www.4d4y.com/forum/uc_server/data/avatar/000/00/00/12_avatar_small.jpg" alt=""/></div>
<cite><a href="space.php?uid=12">bob</a></cite>
<div class="postact">发表于 2026-12-01 10:00</div>
<strong id="postnum100001">1</strong>
<p><em><a href="faq.php?action=grouppermission&amp;searchgroupid=18">老鸟</a></em></p>
<p><img src="images/default/star_level3.gif" alt="Rank: 6"/></p>
<dl class="profile s_clear"><dt>UID</dt><dd>12&nbsp;</dd><dt>帖子</dt><dd>2048&nbsp;</dd><dt>积分</dt><dd>88&nbsp;</dd><dt>注册时间</dt><dd>2009-6-24&nbsp;</dd></dl>
<dl class="s_clear"><dt>精华</dt><dd>3&nbsp;</dd><dt>阅读权限</dt><dd>20&nbsp;</dd><dt>来自</dt><dd>上海&nbsp;</dd><dt>在线时间</dt><dd>1200 小时&nbsp;</dd><dt>最后登录</dt><dd>2026-12-01&nbsp;</dd></dl>
</div>
<div class="postmessage" id="postmessage_100001">
先用的是 Kindle，pdf 体验一般。<br/>
后来换了 10 寸的，看扫描版舒服多了。
<img src="https://www.4d4y.com/forum/attachments/month_2612/20261201_abc123.jpg" alt="设备照片"/>
<img src="https://www.4d4y.com/forum/images/smilies/smile.gif" alt="[微笑]"/>
</div>
<div class="signatures">签名：只用墨水屏</div>
</div>
<div id="post_100002">
<div class="postauthor">
<div class="avatar"><img src="https://www.4d4y.com/forum/uc_server/data/avatar/000/00/00/13_avatar_small.jpg" alt=""/></div>
<cite><a href="space.php?uid=13">carol</a></cite>
<div class="postact">发表于 2026-12-01 11:20</div>
<strong id="postnum100002">2</strong>
</div>
<div class="quote"><blockquote>bob 发表于 2026-12-01 10:00<br/>先用的是 Kindle</blockquote></div>
<div class="postmessage" id="postmessage_100002">
<p>楼主试试用 koreader，PDF 重排能好一点。</p>
<p>附件里有配置文件。</p>
<img src="https://www.4d4y.com/forum/attachments/month_2612/20261201_def456.png" alt="配置"/>
</div>
</div>
<div class="pages"><a href="viewthread.php?tid=9002&amp;page=2">2</a></div>
</body></html>"#
}

pub const TID: u32 = 9002;
