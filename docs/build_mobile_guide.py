#!/usr/bin/env python3
"""Build the mobile preview roadmap and guide using reportlab. Run from repo root."""
from pathlib import Path
from xml.sax.saxutils import escape
import re
import textwrap
from reportlab.lib import colors
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import getSampleStyleSheet, ParagraphStyle
from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, PageBreak, LongTable, TableStyle, Image, Preformatted, KeepTogether, Flowable

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / 'output/pdf/OmniRecovery-mobile-roadmap-and-guide.pdf'
OUTPUT.parent.mkdir(parents=True, exist_ok=True)
NAVY = colors.HexColor('#18304f')
TEAL = colors.HexColor('#087f8c')
BLUE = colors.HexColor('#1666c5')
PALE = colors.HexColor('#edf5fc')
GRAY = colors.HexColor('#526174')
styles = getSampleStyleSheet()
styles.add(ParagraphStyle(name='BodyGuide',fontName='Helvetica',fontSize=9.1,leading=13.5,textColor=NAVY,spaceAfter=7,allowWidows=0,allowOrphans=0))
styles.add(ParagraphStyle(name='CellGuide',parent=styles['BodyGuide'],fontSize=8,leading=11,spaceAfter=0,wordWrap='CJK'))
styles.add(ParagraphStyle(name='SmallGuide',parent=styles['BodyGuide'],fontSize=8,leading=11,textColor=GRAY))
styles['Heading1'].keepWithNext=1;styles['Heading2'].keepWithNext=1;styles['Heading3'].keepWithNext=1
styles['Heading1'].textColor=NAVY;styles['Heading1'].fontSize=23;styles['Heading1'].leading=28;styles['Heading1'].spaceAfter=15
styles['Heading2'].textColor=TEAL;styles['Heading2'].fontSize=15;styles['Heading2'].leading=19;styles['Heading2'].spaceBefore=14;styles['Heading2'].spaceAfter=9
styles['Heading3'].textColor=BLUE;styles['Heading3'].fontSize=11;styles['Heading3'].leading=15
WIDTH=A4[0]-92

def ascii_marks(s):
 return s.replace('\u2011','-').replace('\u2013','-').replace('\u2014',' - ').replace('\u2019',"'").replace('\u2018',"'").replace('\u201c','"').replace('\u201d','"').replace('→',' / ').replace('·',' | ').replace('\u2026','...')

ANCHORS = {
 'PROJECT_AUDIT.md':'audit', 'mobile-build-plan.md':'plan', 'mobile-workflows.md':'workflows',
 'forensic-integrations.md':'integrations', 'validation-2026-12-01.md':'validation',
 'THIRD_PARTY_NOTICES.md':'notices',
}

def rich(s):
 s=escape(ascii_marks(s))
 def link(match):
  label, target = match.groups()
  if target.startswith('https:'):
   return '<link color="#1666c5" href="'+target+'">'+label+'</link>'
  anchor=ANCHORS.get(target.split('/')[-1])
  if anchor:
   return '<link color="#1666c5" href="#'+anchor+'">'+label+'</link>'
  return label+' (source bundle)'
 s=re.sub(r'\[([^\]]+)\]\(([^)]+)\)',link,s)
 s=re.sub(r'`([^`]+)`',r'<font face="Courier">\1</font>',s)
 s=re.sub(r'\*\*([^*]+)\*\*',r'<b>\1</b>',s)
 return s

def para(s,style='BodyGuide'):return Paragraph(rich(s),styles[style])

class Map(Flowable):
 def __init__(self):Flowable.__init__(self);self.width=WIDTH;self.height=156
 def draw(self):
  c=self.canv
  for x,title,body,color in [(0,'ANDROID','Selected files and archives',TEAL),(171,'DESKTOP','Acquisition and analysis',BLUE),(342,'iOS - PLANNED','Sandboxed imports',colors.HexColor('#7763b0'))]:
   c.setFillColor(color);c.roundRect(x,78,WIDTH/3-9,68,9,fill=1,stroke=0)
   c.setFillColor(colors.white);c.setFont('Helvetica-Bold',10);c.drawString(x+12,122,title)
   c.setFont('Helvetica',8);c.drawString(x+12,101,body)
  c.setFillColor(PALE);c.roundRect(0,3,WIDTH,48,8,fill=1,stroke=0)
  c.setFillColor(NAVY);c.setFont('Helvetica-Bold',11);c.drawCentredString(WIDTH/2,31,'Preserve / Inspect / Verify / Report')
  c.setFont('Helvetica',8);c.drawCentredString(WIDTH/2,15,'Verified source bytes, bounded tools, explicit capability limits')
  c.setStrokeColor(TEAL)
  for x in [78,249,420]:c.line(x,78,x,51)

def md_file(name):
 lines=(ROOT/name).read_text().splitlines();items=[];i=0
 while i<len(lines):
  line=lines[i].strip()
  if not line:i+=1;continue
  if line.startswith('```'):
   language=line[3:];code=[];i+=1
   while i<len(lines) and not lines[i].strip().startswith('```'):code.append(lines[i]);i+=1
   i+=1
   if language=='mermaid':
    items.append(para('Workflow diagram: the authoritative source diagram is included in the linked repository document.','SmallGuide'))
   else:
    wrapped='\n'.join('\n'.join(textwrap.wrap(ascii_marks(x),width=90,replace_whitespace=False,drop_whitespace=False)) or ' ' for x in code)
    items.append(Preformatted(wrapped,ParagraphStyle(name='CodeGuide',fontName='Courier',fontSize=7.4,leading=10,textColor=NAVY,backColor=PALE,borderPadding=7,spaceAfter=12)))
   continue
  if line.startswith('|'):
   table=[]
   while i<len(lines) and lines[i].strip().startswith('|'):
    row=[x.strip() for x in lines[i].strip().strip('|').split('|')]
    if not all(re.fullmatch(r':?-+:?',x) for x in row):table.append(row)
    i+=1
   n=max(len(r) for r in table)
   weights={2:[.26,.74],3:[.19,.27,.54],4:[.12,.27,.27,.34]}.get(n,[1/n]*n)
   rows=[[para(cell,'CellGuide') for cell in row+['']*(n-len(row))] for row in table]
   t=LongTable(rows,colWidths=[WIDTH*w for w in weights],repeatRows=1,hAlign='LEFT')
   t.setStyle(TableStyle([('BACKGROUND',(0,0),(-1,0),PALE),('VALIGN',(0,0),(-1,-1),'TOP'),('LINEBELOW',(0,0),(-1,0),1,TEAL),('LINEBELOW',(0,1),(-1,-1),.4,colors.HexColor('#dbe5ee')),('LEFTPADDING',(0,0),(-1,-1),6),('RIGHTPADDING',(0,0),(-1,-1),6),('TOPPADDING',(0,0),(-1,-1),7),('BOTTOMPADDING',(0,0),(-1,-1),7)]))
   items.extend([t,Spacer(1,10)]);continue
  if line.startswith('#'):
   level=len(line)-len(line.lstrip('#'));items.append(para(line.lstrip('# '),'Heading'+str(min(level,3))));i+=1;continue
  if line.startswith('- ') or re.match(r'^\d+\. ',line):
   items.append(para(line));i+=1;continue
  text=[line];i+=1
  while i<len(lines) and lines[i].strip() and not lines[i].lstrip().startswith(('#','|','```','- ')) and not re.match(r'^\d+\. ',lines[i].strip()):text.append(lines[i].strip());i+=1
  items.append(para(' '.join(text)))
 return items

def footer(c,doc):
 c.saveState();c.setStrokeColor(colors.HexColor('#dbe5ee'));c.line(46,42,A4[0]-46,42)
 c.setFillColor(GRAY);c.setFont('Helvetica',7.5);c.drawString(46,29,'OmniRecovery | 0.3.12 preview | 1 December 2026');c.drawRightString(A4[0]-46,29,str(doc.page));c.restoreState()

story=[Spacer(1,27),para('OmniRecovery','Heading1'),para('Mobile-first recovery','Heading1'),para('Engineering roadmap and user guide','Heading2'),para('0.3.12 preview / 1 December 2026','SmallGuide'),Spacer(1,18),Map(),Spacer(1,17),para('Start here','Heading2'),para('The mobile workflows in this guide use accessible files, supplied backups and credentials, verified acquisition copies and separately installed forensic engines. New native iOS, mobile AI, MTP-only browsing and deeper SQLite recovery remain open work.'),para('Read the implementation matrix before treating a requested feature as available. A package build or successful fixture is not proof of every phone model or backup version.'),Spacer(1,10)]
for number,title in enumerate(['Project audit and source gaps','Mobile requirements and acceptance milestones','Mobile and chat operating guide','Upstream repositories and integration status','Validation evidence and open hardware checks','Third-party distribution notices'],1):story.append(para(f'{number:02d}  {title}'))
for name in ['docs/PROJECT_AUDIT.md','docs/mobile-build-plan.md','docs/mobile-workflows.md','docs/forensic-integrations.md','docs/validation-2026-12-01.md','THIRD_PARTY_NOTICES.md']:
 story.append(PageBreak());story.append(Paragraph('<a name="'+ANCHORS[Path(name).name]+'"/>',styles['SmallGuide']));story.extend(md_file(name))
story.append(Spacer(1,18));story.append(para('Desktop navigation reference','Heading1'));story.append(para('Earlier representative screenshot. It illustrates the selected-phone layout, not a new physical-device test. For current 0.3.12 controls, follow the mobile workflow chapter.','SmallGuide'))
image=ROOT/'docs/images/selected-phone-dashboard.png'
if image.exists():
 picture=Image(str(image));picture.drawHeight=WIDTH*picture.imageHeight/picture.imageWidth;picture.drawWidth=WIDTH;story.append(picture)
story.extend([Spacer(1,16),para('Recovery route','Heading2'),para('Choose the source first. Current phone files use the file manager. Supplied encrypted chat backups use the decryption workspace. Deleted filesystem entries need an accessible filesystem image. Signature matches require review and do not prove a file was deleted.')])
SimpleDocTemplate(str(OUTPUT),pagesize=A4,rightMargin=46,leftMargin=46,topMargin=43,bottomMargin=56,title='OmniRecovery mobile roadmap and guide',author='OmniRecovery contributors').build(story,onFirstPage=footer,onLaterPages=footer)
print(OUTPUT)
