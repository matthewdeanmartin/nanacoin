"""Exercise the actual static Pages build. No board or outside requests allowed.

Build with the Pages base href, then:
uv run --with playwright python scripts/showcase-check.py
On Windows this uses installed Edge; elsewhere install Playwright Chromium.
"""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import os
import re
import threading
import struct
from html.parser import HTMLParser
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[1]
# Must match the base href the site was built with, so this harness serves it
# the way Pages will. Taken from the environment the workflow already sets,
# rather than repeated here where it would drift.
PREFIX = os.environ.get('BASE_HREF', '/nanacoin/')
if not (PREFIX.startswith('/') and PREFIX.endswith('/')):
    raise SystemExit(f'BASE_HREF must start and end with "/": {PREFIX!r}')

class Static(SimpleHTTPRequestHandler):
    def do_GET(self):
        if not self.path.startswith(PREFIX):
            self.send_error(404)
            return
        self.path = '/' + self.path[len(PREFIX):]
        super().do_GET()

    def log_message(self, *_):
        pass

def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), partial(Static, directory=str(ROOT / 'dist/nanacoin-web/browser')))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}{PREFIX}'
    forbidden = []
    errors = []
    try:
        with sync_playwright() as p:
            channel = os.environ.get('SHOWCASE_BROWSER', 'msedge' if os.name == 'nt' else 'chromium')
            browser = p.chromium.launch(headless=True, **({} if channel == 'chromium' else {'channel': channel}))
            print(f'Showcase browser: {browser.browser_type.name} {browser.version} (channel={channel}); BASE_HREF={PREFIX}')
            page = browser.new_page(viewport={'width': 1024, 'height': 768})
            page.on('pageerror', lambda e: errors.append(str(e)))
            def network(route):
                url = urlsplit(route.request.url)
                if url.netloc != urlsplit(base).netloc or '/api/' in url.path:
                    forbidden.append(route.request.url)
                    route.abort()
                else:
                    route.continue_()
            page.route('**/*', network)
            def viewport(width, height):
                page.set_viewport_size({'width': width, 'height': height})
                # Resize acknowledgement can precede the responsive layout update.
                # Wait for the actual viewport and menu breakpoint, not a timer.
                page.wait_for_function('''([width, height]) => {
                    const toggle = document.querySelector('.menu-toggle');
                    return innerWidth === width && innerHeight === height && toggle
                        && (getComputedStyle(toggle).display !== 'none') === (width <= 980);
                }''', arg=[width, height])

            def open_navigation():
                # Use a DOM locator: the mobile nav is intentionally absent from
                # the accessibility tree while closed.
                nav = page.locator('#site-navigation')
                toggle = page.locator('.menu-toggle')
                if page.viewport_size['width'] <= 980:
                    expect(toggle).to_be_visible()
                    if toggle.get_attribute('aria-expanded') != 'true':
                        toggle.click()
                    expect(toggle).to_have_attribute('aria-expanded', 'true')
                else:
                    expect(toggle).not_to_be_visible()
                expect(nav).to_be_visible()
                return nav

            def navigation_closed():
                # Escape/click dispatch finishes before Angular necessarily paints
                # the closed state. A later resize must not sample the old state.
                expect(page.locator('.menu-toggle')).to_have_attribute('aria-expanded', 'false')
                expect(page.locator('#site-navigation details[open]')).to_have_count(0)
                if page.viewport_size['width'] <= 980:
                    expect(page.locator('#site-navigation')).not_to_be_visible()

            def navigate(label):
                nav = open_navigation()
                # Find the link's actual dropdown instead of maintaining a second
                # menu map here. Native details exposes its state through open.
                group = nav.locator('details').filter(has=page.locator('a').filter(has_text=re.compile('^' + re.escape(label) + '$')))
                if group.count() and not group.evaluate('e => e.open'):
                    group.locator('summary').click()
                link = nav.get_by_role('link', name=label, exact=True)
                link.click()
                expect(page.locator('#site-navigation a').filter(has_text=re.compile('^' + re.escape(label) + '$'))).to_have_attribute('aria-current', 'page')
                navigation_closed()
            def check_offer_qr(card):
                # Each QR has a usable ordinary link, the Pages prefix, and an
                # exact offer identity. Opening it shows only that detail card.
                qr = card.locator('app-offer-qr')
                expect(qr.locator('img')).to_be_visible()
                expect(qr.locator('img')).to_have_js_property('naturalWidth', 160)
                href = qr.get_by_role('link', name='Open this offer on another device').get_attribute('href')
                assert href.startswith(base + '#/'), href
                assert 'offer=' in urlsplit(href).fragment, href
                before = card.locator('h2, h3').first.inner_text()
                page.goto(href)
                expect(page.locator('app-offer-selection')).to_contain_text('Shared offer')
                expect(page.locator('#main-content article:visible')).to_have_count(1)
                expect(page.locator('#main-content article:visible').locator('h2, h3').first).to_have_text(before)
                page.screenshot(path=str(screenshots / 'offer-detail.png'), full_page=True)
                page.get_by_role('link', name='Show all offers', exact=True).click()
                expect(page.locator('app-offer-selection')).not_to_contain_text('Shared offer')
                return href

            # Social crawlers see the response HTML without executing Angular.
            class PreviewMetadata(HTMLParser):
                def __init__(self):
                    super().__init__()
                    self.tags = {}
                def handle_starttag(self, tag, attrs):
                    values = dict(attrs)
                    if tag == 'meta':
                        self.tags[values.get('property', values.get('name', ''))] = values.get('content')
            document = page.request.get(base)
            assert document.ok
            metadata = PreviewMetadata()
            metadata.feed(document.text())
            assert metadata.tags['og:url'] == 'https://matthewdeanmartin.github.io/nanacoin/'
            assert metadata.tags['og:title'] and metadata.tags['og:description']
            assert metadata.tags['og:image'] == 'https://matthewdeanmartin.github.io/nanacoin/nanacoin-card.png'
            preview = page.request.get(base + 'nanacoin-card.png')
            assert preview.ok and preview.headers['content-type'].startswith('image/png')
            assert struct.unpack('>II', preview.body()[16:24]) == (1200, 630)
            screenshots = ROOT / '__screenshots__'
            screenshots.mkdir(exist_ok=True)
            # Starting from the welcome page must start a tour, not just log in.
            page.goto(base + '#/market')
            page.get_by_role('button', name='Take a tour as Nana', exact=True).click()
            tour = page.get_by_role('complementary', name='Guided tour')
            expect(tour).to_be_visible()
            expect(tour).to_contain_text('1 /')
            tour.get_by_role('button', name='Next', exact=True).click()
            expect(page).to_have_url(re.compile(r'#/list$'))
            expect(tour).to_contain_text('2 /')
            tour.get_by_role('button', name='Previous', exact=True).click()
            expect(page).to_have_url(re.compile(r'#/market$'))
            expect(tour.get_by_role('progressbar', name='Tour progress')).to_have_attribute('aria-valuenow', '1')
            viewport(390, 844)
            bounds = tour.bounding_box()
            assert bounds['x'] >= 0 and bounds['x'] + bounds['width'] <= 390
            page.screenshot(path=str(screenshots / 'tour-mobile.png'))
            viewport(1024, 768)
            total = int(tour.get_by_role('progressbar').get_attribute('aria-valuemax'))
            visited = []
            for step in range(1, total):
                tour.get_by_role('button', name='Next', exact=True).click()
                expect(tour.get_by_role('progressbar')).to_have_attribute('aria-valuenow', str(step + 1))
                visited.append(urlsplit(page.url).fragment)
            assert '/nana?tab=members' in visited and '/wealth' in visited
            tour.get_by_role('button', name='Finish tour', exact=True).click()
            expect(tour).not_to_be_visible()
            # Keep the rest of the showcase in a fresh demonstration household.
            page.evaluate('sessionStorage.clear()')
            page.goto(base + '#/about')
            page.reload()
            expect(page.get_by_role('heading', name='A small bank. A very large notebook.')).to_be_visible()
            page.keyboard.press('?')
            expect(page.get_by_role('dialog', name='Keyboard shortcuts')).to_be_visible()
            page.keyboard.press('Escape')
            expect(page.get_by_role('dialog', name='Keyboard shortcuts')).not_to_be_visible()
            assert page.get_by_role('navigation', name='Main navigation').evaluate('e => getComputedStyle(e).flexDirection') == 'row'
            about_width = page.locator('#main-content').bounding_box()['width']
            assert 840 <= about_width <= 850, about_width
            assert page.locator('.energy-chart').first.evaluate('e => e.scrollWidth <= e.clientWidth')
            expect(page.locator('.demobar')).to_contain_text('Demo of Nanacoin! A non-crypto household currency!')
            expect(page.locator('.demobar').get_by_role('link',name='Nanacoin Specification (2026)')).to_have_attribute('href','#/specification')
            expect(page.locator('.demobar').get_by_role('link',name='Inspired by SMBC')).to_have_count(0)
            expect(page.locator('footer.keyboard-footer').get_by_role('link',name='Inspired by SMBC',exact=True)).to_have_attribute('href','https://www.smbc-comics.com/comic/nanacoin')
            navigate('Lemon Bars')
            expect(page.get_by_role('heading', name='Vegan lemon bars', exact=True)).to_be_visible()
            navigate('About Nana-nickles')
            expect(page.get_by_role('heading', name='Nana-nickles: pocket-sized promises')).to_be_visible()
            navigate('SMBC')
            expect(page.get_by_role('heading', name='Inspired by SMBC', exact=True)).to_be_visible()
            expect(page.get_by_role('link', name='SMBC: Nanacoin')).to_have_attribute('href', 'https://www.smbc-comics.com/comic/nanacoin')
            expect(page.get_by_role('link', name='SMBC merch store')).to_have_attribute('href', 'https://smbc-store.myshopify.com/')
            expect(page.get_by_role('link', name='SMBC on Patreon')).to_have_attribute('href', 'https://www.patreon.com/ZachWeinersmith')
            expect(page.get_by_role('link', name='A City on Mars', exact=True)).to_have_attribute('href', re.compile(r'^https://www\.amazon\.com/s\?'))
            navigate('NanaCoin vs Crypto')
            expect(page.get_by_role('heading', name='A small bank. A very large notebook.')).to_be_visible()
            page.get_by_role('link',name='Get your own!',exact=True).click()
            expect(page.get_by_role('heading',name='Docs',exact=True)).to_be_visible()
            for topic in ['My Account','Mail','Market','Loans & lotto','Nana','Reports','Hardware','Start']:
                page.get_by_role('tab',name=topic,exact=True).click()
                expect(page.locator('app-docs [role="tabpanel"]')).to_have_count(1)
                expect(page.locator('app-docs [role="tabpanel"] h2')).to_be_visible()
            viewport(320, 844)
            page.get_by_role('tab',name='Hardware',exact=True).click()
            expect(page.locator('app-docs')).to_contain_text('ESP32-S3-N16R8')
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            navigate('The Notebook')
            page.get_by_role('link', name='Vegetarian and vegan recipes').click()
            expect(page.get_by_role('heading', name='Vegan lemon bars', exact=True)).to_be_visible()
            navigate('The Notebook')
            expect(page.locator('app-public-ledger .ledger-row').first).to_be_visible()
            for example in ['Partial refund: one damaged sketchbook', 'Watercolor fund: a gift from Dad', 'Digital art: Moonlit garden', 'Loan interest']:
                expect(page.locator('app-public-ledger .ledger-row').filter(has_text=example).first).to_be_visible()
            page.keyboard.press('j')
            expect(page.locator('app-public-ledger .ledger-row').nth(0)).to_be_focused()
            page.keyboard.press('j')
            expect(page.locator('app-public-ledger .ledger-row').nth(1)).to_be_focused()
            page.keyboard.press('0')
            expect(page.locator('app-public-ledger .ledger-row').nth(0)).to_be_focused()
            page.get_by_label('Category').select_option('LABOR')
            expect(page.locator('app-public-ledger .ledger-row').first).to_contain_text('Organize the bookshelf')
            page.get_by_label('Category').select_option('ALL')
            page.get_by_label('Spiral-bound notebook', exact=True).check()
            page.get_by_label('Handwritten cursive', exact=True).check()
            page.evaluate('document.fonts.load(\'20px "Nana Hand"\')')
            assert page.evaluate('document.fonts.check(\'20px "Nana Hand"\')')
            screenshots = ROOT / '__screenshots__'
            screenshots.mkdir(exist_ok=True)
            page.screenshot(path=str(screenshots / 'notebook.png'))
            viewport(390, 844)
            page.screenshot(path=str(screenshots / 'notebook-mobile.png'))
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            expect(page.get_by_role('navigation', name='Main navigation')).not_to_be_visible()
            page.get_by_role('button', name='Open navigation menu').click()
            expect(page.get_by_role('navigation', name='Main navigation')).to_be_visible()
            assert page.get_by_role('navigation', name='Main navigation').evaluate('e => getComputedStyle(e).flexDirection') == 'column'
            page.screenshot(path=str(screenshots / 'menu-mobile.png'))
            page.keyboard.press('Escape')
            expect(page.get_by_role('button', name='Open navigation menu')).to_be_focused()
            expect(page.get_by_role('navigation', name='Main navigation')).not_to_be_visible()
            navigate('Board Health')
            expect(page.get_by_role('navigation', name='Main navigation')).not_to_be_visible()
            expect(page.get_by_role('heading', name='Board health')).to_be_visible()
            page.get_by_role('button', name='Refresh readings').click()
            viewport(1024, 768)
            page.get_by_role('link', name='NanaCoin app', exact=True).click()
            page.get_by_role('button', name=re.compile(r'^Log in as Dad\b')).click()
            expect(page.locator('app-market')).to_be_visible()
            nav = open_navigation()
            nav.locator('details').filter(has=page.get_by_text('Help', exact=True)).locator('summary').click()
            nav.get_by_role('button', name='Take a tour', exact=True).click()
            expect(tour).to_be_visible()
            expect(tour).to_contain_text('Member')
            member_total = int(tour.get_by_role('progressbar').get_attribute('aria-valuemax'))
            assert member_total < total
            tour.get_by_role('button', name='Exit tour', exact=True).click()
            expect(tour).not_to_be_visible()
            page.goto(base + '#/settings?tab=settings-mastodon')
            settings_url = page.url
            for attempt in range(2):
                page.get_by_role('button', name='Connect', exact=True).click()
                expect(page.get_by_role('status').filter(has_text='mastodon connection disabled in demo mode').last).to_be_visible()
                assert page.url == settings_url
                assert page.evaluate("sessionStorage.getItem('nanacoin:mastodon:oauth')") is None
            navigate('Market')
            # The market loads on demand; measure once it has been laid out.
            expect(page.locator('#main-content app-market')).to_be_visible()
            account_left = page.locator('#site-navigation summary').filter(has_text=re.compile('^My Account$')).bounding_box()['x']
            content_left = page.locator('#main-content').bounding_box()['x']
            # Grid tracks and font metrics can yield fractional CSS positions.
            # Two CSS pixels still catches a visibly separate left edge.
            alignment_delta = abs(account_left - content_left)
            assert alignment_delta <= 2, (account_left, content_left, alignment_delta)
            for label, selector in [('Market', '#market-sell article'), ('Forex', 'app-forex article'), ('Gift Requests', 'app-gift-requests article'), ('Digital Art', 'app-art article'), ('Lotto', 'app-lotto article')]:
                navigate(label)
                card = page.locator(selector).filter(has=page.locator('app-offer-qr')).first
                check_offer_qr(card)
            for tab, selector in [('Offers to Buy', '#market-buy article'), ('Good Deeds', '#market-deeds article')]:
                navigate('Market')
                page.get_by_role('tab', name=re.compile('^' + tab)).click()
                check_offer_qr(page.locator(selector).first)
            # A stale QR must not display a different offer or an action button.
            page.goto(base + '#/market?offer=not-an-offer&tab=market-sell')
            expect(page.locator('app-offer-selection')).to_contain_text('This offer is no longer available')
            expect(page.locator('#main-content article:visible')).to_have_count(0)
            navigate('Market')
            page.keyboard.press('n')
            expect(page.locator('app-market input[name="title"]')).to_be_focused()
            page.keyboard.type('gh?')
            expect(page.locator('app-market input[name="title"]')).to_have_value('gh?')
            expect(page.get_by_role('dialog', name='Keyboard shortcuts')).not_to_be_visible()
            page.locator('app-market input[name="title"]').fill('')
            page.locator('app-market h1').first.click()
            for label in ['My Account', 'Forex', 'Offers', 'Send Money', 'Messages', 'Invitations', 'Loans', 'Lotto', 'Economy', 'Market']:
                navigate(label)
                expect(page.locator('main h1').first).to_be_visible()
            viewport(390, 844)
            for label in ['Send Money', 'Messages', 'Invitations', 'Loans', 'Lotto', 'Offers']:
                navigate(label)
                expect(page.locator('main h1').first).to_be_visible()
                expect(page.get_by_role('navigation', name='Main navigation')).not_to_be_visible()
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1'), (label, page.locator('main *').evaluate_all('els => els.filter(e => e.getBoundingClientRect().right > innerWidth + 1).map(e => ({tag:e.tagName,cls:e.className,text:e.textContent.slice(0,120),width:e.getBoundingClientRect().width}))'))
            viewport(1024, 768)
            navigate('Loans')
            expect(page.get_by_text('Tools for the garden', exact=True)).to_be_visible()
            page.locator('app-loans h1').click()
            for width in [320, 390, 768, 1024]:
                viewport(width, 844)
                expect(page.get_by_label("Draw once when the borrower's balance reaches exactly zero")).to_be_visible()
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1'), ('Loans', width)
                if width == 320:
                    page.screenshot(path=str(screenshots / 'loans-mobile.png'), full_page=True)
            viewport(1024, 768)
            navigate('Lotto')
            lotto = page.locator('app-lotto')
            expect(lotto.get_by_role('button', name='Buy tickets', exact=True)).to_have_count(3)
            expect(lotto.get_by_text('Interest paid to you:', exact=False)).to_have_count(3)
            expect(lotto.get_by_text('Ticket cost:', exact=False)).to_have_count(3)
            draw_titles = ['Winner takes the pool', 'A prize with interest', 'Save and win interest']
            for title in draw_titles:
                open_draw = lotto.locator('article').filter(has=page.get_by_role('heading', name=title, exact=True))
                open_draw.get_by_role('button', name='Buy tickets', exact=True).click()
                ticket_dialog = page.locator('app-dialog-host dialog[open]')
                ticket_dialog.get_by_label('Buy tickets', exact=True).fill('2')
                ticket_dialog.get_by_role('button', name='Confirm', exact=True).click()
                expect(ticket_dialog.get_by_role('heading', name='Confirm ticket purchase')).to_be_visible()
                ticket_dialog.get_by_role('button', name='Buy tickets', exact=True).click()
                expect(open_draw).to_contain_text('Your tickets: 2')
            expect(open_draw).to_contain_text('Principal due back: 2 NC')
            navigate('My Account')
            page.get_by_role('tab', name=re.compile(r'^Lotto')).click()
            expect(page.locator('#panel-lotto')).to_contain_text('Save and win interest')
            expect(page.locator('#panel-lotto')).to_contain_text('NC net')
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button', name='Sign in another account').click()
            page.get_by_role('button', name=re.compile(r'^Log in as Nana\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Nana', exact=True)).to_be_visible()
            expect(page.locator('app-login-form')).not_to_be_visible()
            expect(page.locator('app-history')).to_be_visible()
            # Exercise both directions across the breakpoint, including reopening
            # the mobile menu immediately after Escape and a desktop visit.
            for width in [320, 390, 768, 1024, 1280, 768, 320, 1024]:
                viewport(width, 844)
                nav = open_navigation()
                group=nav.locator('details:has(a[href="#/nana"])')
                expect(group).to_have_count(1)
                if not group.evaluate('e=>e.open'): group.locator('summary').click()
                expect(group.get_by_role('link',name='My Account',exact=True)).to_be_visible()
                expect(group.get_by_role('link',name='Household',exact=True)).to_be_visible()
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1'), ('Nana menu',width)
                if width>=1024:
                    assert nav.evaluate('e=>e.getBoundingClientRect().bottom-e.getBoundingClientRect().top<70'), ('Wrapped Nana menu',width)
                    brand_box = page.locator('.brand').evaluate('e=>{const r=e.getBoundingClientRect();return {left:r.left,right:r.right,width:r.width}}')
                    assert brand_box['left'] >= 0, ('Clipped brand', width, brand_box)
                page.keyboard.press('Escape')
                navigation_closed()
            viewport(1024, 768)
            navigate('My Account')
            expect(page.get_by_role('tab',name=re.compile('^Transactions'))).to_have_attribute('aria-selected','true')
            expect(page.get_by_role('button',name='Reverse',exact=True)).to_have_count(0)
            for label in ['TODO','Loans & debts','Lotto','My offers','My forex bids','Transactions']:
                page.get_by_role('tab',name=re.compile('^'+re.escape(label))).click()
                expect(page.get_by_role('tabpanel')).to_have_count(1)
            navigate('Offers')
            check_offer_qr(page.locator('app-offers article').filter(has=page.locator('app-offer-qr')).first)
            navigate('Nana as Central Bank')
            bank = page.locator('app-central-bank')
            expect(bank.locator('#cb-reserve')).to_contain_text('$100.00')
            bank.locator('.chart-controls select').select_option('all')
            expect(bank.get_by_role('row').filter(has_text='New coins issued to Nana')).to_contain_text('1,000 NC')
            expect(bank.get_by_role('row').filter(has_text='Real dollars recorded into the household')).to_contain_text('$300.00')
            expect(bank.get_by_role('row').filter(has_text='Loans Nana made / repaid to her')).to_contain_text('10 /')
            page.screenshot(path=str(screenshots / 'central-bank.png'), full_page=True)
            navigate('Household')
            expect(page.get_by_role('tab',name='Ledger',exact=True)).to_have_attribute('aria-selected','true')
            expect(page.locator('#full-ledger')).to_be_visible()
            expect(page.locator('#members')).not_to_be_visible()
            page.screenshot(path=str(screenshots / 'household-tabs.png'))
            for label in ['Members','Money','Demo data','Ledger']:
                page.get_by_role('tab',name=label,exact=True).click()
                expect(page.get_by_role('tabpanel')).to_have_count(1)
            page.get_by_role('tab',name='Money',exact=True).click()
            expect(page.get_by_role('button',name='Issue',exact=True)).to_be_visible()
            expect(page.get_by_role('button',name='Record dollars held',exact=True)).to_be_visible()
            page.get_by_role('tab',name='Lotto',exact=True).click()
            expect(page.get_by_role('heading',name='Create a lotto',exact=True)).to_be_visible()
            viewport(390, 844)
            page.get_by_role('button', name='Resolve all lottos now', exact=True).click()
            expect(page.get_by_role('status').filter(has_text='Resolved 3 lottos.')).to_be_visible()
            page.get_by_role('button', name='Resolve all lottos now', exact=True).click()
            expect(page.get_by_role('status').filter(has_text='No pending lottos to resolve.')).to_be_visible()
            viewport(1024, 768)
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button', name='Sign in another account').click()
            page.get_by_role('button', name=re.compile(r'^Log in as Dad\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Dad', exact=True)).to_be_visible()
            navigate('Lotto')
            for title in draw_titles:
                result = lotto.locator('article').filter(has=page.get_by_role('heading', name=title, exact=True))
                expect(result).to_contain_text('settled')
                expect(result).to_contain_text('Winner: Dad')
                expect(result).to_contain_text('Ticket cost: 2 NC')
                expect(result).to_contain_text('Interest paid to you: ' + ('0 NC' if title == draw_titles[0] else '0.1 NC'))
                expect(result).to_contain_text('Principal returned: 2 NC' if title == draw_titles[2] else 'Prize paid: 2 NC')
            expect(lotto.get_by_role('button', name='Buy tickets', exact=True)).to_have_count(0)
            navigate('My Account')
            page.get_by_role('tab', name=re.compile(r'^Lotto')).click()
            expect(page.locator('#panel-lotto')).to_contain_text('No pending tickets.')
            expect(page.locator('#panel-lotto')).to_contain_text('+0.1 NC net')
            navigate('Economy')
            indicators = page.locator('.economy-stats')
            expect(indicators.locator('app-economy-stat')).to_have_count(6)
            for label in ['employment', 'inflation', 'GDP', 'money supply', 'exchange rate', 'interest rate']:
                expect(indicators.get_by_role('button', name=label, exact=True)).to_be_visible()
            employment = indicators.get_by_role('button', name='employment', exact=True)
            employment_help = page.locator('#employment-help-description')
            expect(employment_help).not_to_be_visible()
            employment.hover()
            expect(employment_help).to_be_visible()
            expect(employment_help).to_contain_text('365 days')
            expect(employment_help).to_contain_text('available history may be shorter')
            page.locator('app-economy h1').hover()
            expect(employment_help).not_to_be_visible()
            employment.focus()
            expect(employment_help).to_be_visible()
            employment.press('Escape')
            expect(employment_help).not_to_be_visible()
            # Phone-width cards and tap toggling must work without label overflow.
            viewport(390, 844)
            interest = indicators.get_by_role('button', name='interest rate', exact=True)
            interest_help = page.locator('#interest-help-description')
            interest.click()
            expect(interest_help).to_be_visible()
            expect(interest_help).to_contain_text('weighted by outstanding loan principal')
            expect(interest_help).to_contain_text('normalized to 365 days')
            interest.click()
            expect(interest_help).not_to_be_visible()
            assert indicators.locator('.stat').evaluate_all('cards => cards.every(e => e.scrollWidth <= e.clientWidth + 1)')
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            assert indicators.locator('.stat').evaluate_all('cards => cards.every(e => e.scrollWidth <= e.clientWidth + 1)')
            expect(page.get_by_text('Exchange rates', exact=True)).to_be_visible()
            expect(page.get_by_role('listitem').filter(has_text='Completed trades')).to_be_visible()
            navigate('Send Money')
            page.get_by_role('tab', name='Setup Allowance').click()
            expect(page.get_by_role('heading', name='Setup Allowance', exact=True)).to_be_visible()
            allowance_to = page.get_by_label('To')
            allowance_to.select_option('account-user-4')
            expect(allowance_to).not_to_have_value('')
            page.get_by_label('Amount').fill('1')
            page.get_by_role('button', name='Save allowance').click()
            page.get_by_role('button', name='Check allowances').click()
            expect(page.get_by_role('status').filter(has_text='Sent 1 due allowance payment.')).to_be_visible()
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button', name='Sign in another account').click()
            page.get_by_role('button', name=re.compile(r'^Log in as Sam\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Sam', exact=True)).to_be_visible()
            navigate('The Notebook')
            allowance = page.locator('.ledger-row').filter(has_text=re.compile(r'Allowance \(\d{4}-\d{2}-\d{2}\)')).first
            allowance.get_by_role('button', name='Refund').click()
            refund_dialog = page.locator('app-dialog-host dialog[open]')
            expect(refund_dialog.get_by_role('heading', name='Refund this payment?')).to_be_visible()
            refund_dialog.get_by_role('button', name='Refund').click()
            expect(page.get_by_role('status').filter(has_text='Refunded.')).to_be_visible()
            page.evaluate("location.hash = '#/nickles'")
            expect(page.get_by_role('heading', name='Nana-nickles')).to_be_visible()
            page.get_by_role('button', name='Create voucher').click()
            expect(page.locator('.voucher-secret')).to_be_visible()
            expect(page.get_by_role('img', name='QR code linking to the Nana-nickle redemption page')).to_be_visible()
            token = page.locator('.voucher-secret').inner_text()
            page.emulate_media(media='print')
            expect(page.locator('.printable-voucher')).to_be_visible()
            assert page.get_by_role('button', name='Create voucher', include_hidden=True).evaluate('e => getComputedStyle(e).visibility') == 'hidden'
            page.emulate_media(media='screen')
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button', name='Sign in another account').click()
            page.get_by_role('button', name=re.compile(r'^Log in as Mom\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Mom', exact=True)).to_be_visible()
            page.evaluate("token => location.hash = '#/redeem?token=' + encodeURIComponent(token)", token)
            expect(page).to_have_url(re.compile(r'#\/redeem$'))
            expect(page.get_by_label('Voucher code', exact=True)).to_have_value(token)
            page.get_by_role('button', name='Redeem once').click()
            expect(page.get_by_role('status').filter(has_text='Redeemed.')).to_be_visible()
            expect(page.get_by_role('heading', name='My voucher redemptions')).to_be_visible()
            expect(page.get_by_text(re.compile(r'Redeem nana-nickle NN-\d+'))).to_be_visible()
            page.get_by_label('Voucher code', exact=True).fill(token)
            page.get_by_role('button', name='Redeem once').click()
            expect(page.get_by_role('status').filter(has_text='already redeemed')).to_be_visible()
            navigate('Gift Requests')
            expect(page.get_by_role('heading', name='Gift Requests', exact=True)).to_be_visible()
            paints = page.locator('app-gift-requests article').filter(has_text='Help me buy watercolor paints')
            expect(paints).to_contain_text('From Ivy')
            expect(paints).to_contain_text('8 NC received of 30 NC')
            paints.get_by_label('Amount').fill('1')
            paints.get_by_label('Note (optional)').fill('For the blue paint')
            paints.get_by_role('button', name='Give', exact=True).click()
            gift_dialog = page.locator('app-dialog-host dialog[open]')
            expect(gift_dialog).to_contain_text('1 NC to Ivy')
            gift_dialog.get_by_role('button', name='Give', exact=True).click()
            expect(page.get_by_role('status').filter(has_text='Gift sent.')).to_be_visible()
            expect(paints).to_contain_text('9 NC received of 30 NC')
            page.get_by_role('tab', name=re.compile(r'^Ask for a gift')).click()
            page.get_by_label('What is it for?').fill('Bus fare to the museum')
            page.get_by_label('Target (optional)').fill('5')
            page.get_by_role('button', name='Post request').click()
            expect(page.get_by_role('status').filter(has_text='Gift request posted.')).to_be_visible()
            mine = page.locator('app-gift-requests article').filter(has_text='Bus fare to the museum')
            expect(mine).to_contain_text('Your request')
            expect(mine.get_by_role('button', name='Give')).to_have_count(0)
            mine.get_by_role('button', name='Close request').click()
            page.locator('app-dialog-host dialog[open]').get_by_role('button', name='Close request').click()
            expect(page.get_by_role('status').filter(has_text='Request closed.')).to_be_visible()
            page.get_by_role('tab', name=re.compile(r'^Closed')).click()
            expect(mine).to_contain_text('Closed')
            viewport(320, 844)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            navigate('Demographics')
            expect(page.get_by_role('heading', name='Demographics', exact=True)).to_be_visible()
            roster = page.locator('app-demographics table.roster')
            sam_row = roster.locator('tr').filter(has=page.get_by_role('link', name='Sam', exact=True))
            expect(sam_row.get_by_role('img', name='Moonlit garden')).to_be_visible()
            roster.get_by_role('link', name='Ivy', exact=True).click()
            expect(page.get_by_role('heading', name=re.compile(r'^Ivy'))).to_be_visible()
            profile = page.locator('app-profile')
            expect(profile.locator('section').filter(has_text='From the public ledger').locator('table')).to_contain_text('Total')
            expect(profile.locator('section').filter(has_text='Art collection')).to_contain_text('Little comet')
            expect(profile.locator('section').filter(has_text='Gift requests')).to_contain_text('Help me buy watercolor paints')
            expect(profile.locator('section').filter(has_text='Outstanding offers')).to_be_visible()
            viewport(320, 844)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            navigate('Digital Art')
            expect(page.get_by_role('heading', name='Digital Art', exact=True)).to_be_visible()
            garden = page.locator('app-art article').filter(has_text='Moonlit garden')
            garden_img = garden.get_by_role('img', name='Moonlit garden')
            expect(garden_img).to_be_visible()
            page.wait_for_function('img => img.complete && img.naturalWidth > 0', arg=garden_img.element_handle())
            garden.get_by_role('button', name='Check it matches the registered digest').click()
            expect(garden.get_by_text('Matches the registered digest.')).to_be_visible()
            comet = page.locator('app-art article').filter(has_text='Little comet')
            comet.get_by_role('button', name=re.compile(r'^Buy for')).click()
            buy_dialog = page.locator('app-dialog-host dialog[open]')
            expect(buy_dialog).to_contain_text('to Ivy')
            buy_dialog.get_by_role('button', name='Buy', exact=True).click()
            expect(page.get_by_role('status').filter(has_text='It’s yours.')).to_be_visible()
            page.get_by_role('tab', name=re.compile(r'^Mine')).click()
            comet.get_by_role('button', name='Show on my profile').click()
            expect(page.get_by_role('status').filter(has_text='Now on your profile.')).to_be_visible()
            expect(comet).to_contain_text('on your profile')
            page.get_by_role('tab', name='Make art').click()
            page.get_by_label('Compute from a file on this device', exact=True).set_input_files(str(ROOT / 'public/art/sunshine-badge.svg'))
            expect(page.get_by_label('SHA-256 digest')).to_have_value('d4667bd7997ecf8e212e14b8085c1e5d02508e0cd143315ede10b241a80cfab0')
            page.get_by_label('Title').fill('Second sunshine')
            page.get_by_label('Picture address').fill('https://matthewdeanmartin.github.io/nanacoin/art/sunshine-badge.svg')
            page.get_by_role('button', name='Register edition').click()
            expect(page.get_by_role('status').filter(has_text='Edition registered.')).to_be_visible()
            expect(page.locator('app-art article').filter(has_text='Second sunshine')).to_contain_text('Owned by you')
            sunshine = page.locator('app-art article').filter(has_text='Second sunshine')
            sunshine.get_by_label('Price').fill('3')
            sunshine.get_by_role('button', name='Put on sale').click()
            expect(page.get_by_role('status').filter(has_text='Put on sale.')).to_be_visible()
            viewport(320, 844)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            # Good deeds: Mom claims one in the Market; Nana rewards it with new money.
            navigate('Market')
            page.get_by_role('tab', name=re.compile(r'^Art \(')).click()
            expect(page.locator('#market-art')).to_contain_text('Second sunshine')
            page.get_by_role('tab', name=re.compile(r'^Good Deeds \(')).click()
            deeds = page.locator('#market-deeds')
            expect(deeds).to_be_visible()
            call = deeds.locator('article').filter(has_text='Call a grandparent just to chat')
            call.get_by_role('button', name='I did this').click()
            claim_dialog = page.locator('app-dialog-host dialog[open]')
            claim_dialog.get_by_role('textbox').fill('Called Grandpa Joe for an hour')
            claim_dialog.get_by_role('button', name='Send to Nana').click()
            expect(page.get_by_role('status').filter(has_text='Sent to Nana.')).to_be_visible()
            # Profiles: a bio, loans and lotto, and paging back through history.
            navigate('Demographics')
            page.locator('app-demographics table.roster').get_by_role('link', name='Mom', exact=True).click()
            profile = page.locator('app-profile')
            profile.get_by_role('button', name='Write a bio').click()
            profile.get_by_label('About you').fill('Keeper of the lemon bar recipe')
            profile.get_by_role('button', name='Save', exact=True).click()
            expect(page.get_by_role('status').filter(has_text='Bio saved.')).to_be_visible()
            expect(profile.locator('.profile-bio')).to_have_text('“Keeper of the lemon bar recipe”')
            expect(profile.locator('section').filter(has_text='Loans and lotto')).to_be_visible()
            older = profile.get_by_role('button', name='Include older payments')
            # Dad has more than one 50-row page of payments in the seeded demo.
            navigate('Demographics')
            page.locator('app-demographics table.roster').get_by_role('link', name='Dad', exact=True).click()
            expect(profile.get_by_role('heading', name=re.compile(r'^Dad'))).to_be_visible()
            expect(older).to_be_visible()
            payments = profile.locator('.stat').filter(has_text='payments').locator('span').first.inner_text()
            older.click()
            expect(profile.locator('.stat').filter(has_text='payments').locator('span').first).not_to_have_text(payments)
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button', name='Sign in another account').click()
            page.get_by_role('button', name=re.compile(r'^Log in as Nana\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Nana', exact=True)).to_be_visible()
            navigate('Good Deeds')
            expect(page.get_by_role('heading', name='Good Deeds', exact=True)).to_be_visible()
            claims = page.locator('app-good-deeds .deed-claim')
            expect(claims.filter(has_text='Helped Ivy with fractions')).to_be_visible()
            mom_claim = claims.filter(has_text='Called Grandpa Joe')
            mom_claim.get_by_role('button', name=re.compile(r'^Accept and issue')).click()
            page.locator('app-dialog-host dialog[open]').get_by_role('button', name='Issue reward').click()
            expect(page.get_by_role('status').filter(has_text='Reward issued.')).to_be_visible()
            expect(mom_claim).to_have_count(0)
            add_all = page.get_by_role('button', name=re.compile(r'^Add \d+ good deeds$'))
            expect(add_all).to_have_text('Add 17 good deeds')
            add_all.click()
            page.locator('app-dialog-host dialog[open]').get_by_role('button', name='Post them').click()
            expect(page.get_by_role('status').filter(has_text='Posted 17 good deeds.')).to_be_visible()
            expect(page.get_by_role('button', name='All 25 starter deeds are posted')).to_be_disabled()
            expect(page.locator('app-good-deeds tbody tr')).to_have_count(25)
            viewport(320, 844)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            viewport(1024, 768)
            navigate('Loans')
            loans=page.locator('app-loans')
            expect(loans.get_by_role('tab',name='Apply For Loan',exact=True)).to_have_attribute('aria-selected','true')
            loans.get_by_label('Amount in NC',exact=True).fill('0.10')
            loans.get_by_label('Principal per payment in NC',exact=True).fill('0.01')
            loans.get_by_label('Note',exact=True).fill('Kitchen loan browser review')
            loans.get_by_role('button',name='Post loan application',exact=True).click()
            application=loans.locator('article').filter(has_text='Kitchen loan browser review')
            expect(application).to_contain_text('requested')
            loan_url = check_offer_qr(application)
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button',name='Sign in another account').click()
            page.get_by_role('button',name=re.compile(r'^Log in as Dad\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Dad',exact=True)).to_be_visible()
            page.goto(loan_url)
            expect(loans.locator('article')).to_have_count(1)
            application.get_by_role('button',name='Propose a loan',exact=True).click()
            expect(loans.get_by_role('tab',name='Offer Loan',exact=True)).to_have_attribute('aria-selected','true')
            loans.get_by_role('button',name='Offer loan',exact=True).click()
            expect(application).to_contain_text('offered')
            page.locator('details.account-menu > summary').filter(has_text='Account').click()
            page.get_by_role('button',name='Sign in another account').click()
            page.get_by_role('button',name=re.compile(r'^Log in as Nana\b')).click()
            expect(page.locator('.topbar__who').get_by_text('Nana',exact=True)).to_be_visible()
            page.goto(loan_url)
            expect(loans.locator('article')).to_have_count(1)
            application.get_by_role('button',name='Review & accept',exact=True).click()
            page.locator('app-dialog-host dialog[open]').get_by_role('button',name='Accept & authorize payments',exact=True).click()
            expect(application).to_contain_text('active')
            # Simulate a Pages swap: a running app requests a vanished lazy
            # chunk. A fresh document can load it; a repeated failure must stop.
            specification_chunks = [file for file in (ROOT / 'dist/nanacoin-web/browser').glob('chunk-*.js')
                                    if 'NanaCoin Specification (NCS 2026)' in file.read_text(encoding='utf8')]
            assert len(specification_chunks) == 1
            chunk_path = specification_chunks[0].name
            for repeat_failure in [False, True]:
                recovery_page = browser.new_page()
                recovery_page.route('**/*', network)
                requests = []
                recovery_page.on('request', lambda request: requests.append(request.url) if request.is_navigation_request() else None)
                blocked = {'count': 0, 'enabled': True}
                def old_chunk(route):
                    if blocked['enabled'] and (repeat_failure or blocked['count'] == 0):
                        blocked['count'] += 1
                        route.fulfill(status=404, body='This chunk was replaced', content_type='text/plain')
                    else:
                        route.continue_()
                recovery_page.route('**/' + chunk_path, old_chunk)
                recovery_page.goto(base + '#/specification')
                expect(recovery_page.get_by_role('heading', name='Updating NanaCoin…', exact=True)).to_be_visible()
                if repeat_failure:
                    expect(recovery_page.get_by_role('heading', name='Could not load this page', exact=True)).to_be_visible()
                    assert len(requests) == 2, requests
                    assert blocked['count'] == 2
                    blocked['enabled'] = False
                    recovery_page.get_by_role('button', name='Try again', exact=True).click()
                expect(recovery_page.get_by_role('heading', name='NanaCoin Specification (NCS 2026)', exact=True)).to_be_visible()
                assert urlsplit(recovery_page.url).fragment == '/specification'
                assert len(requests) == (3 if repeat_failure else 2), requests
                expect(recovery_page.locator('app-update-overlay')).not_to_contain_text('Could not load this page')
                # The failed import is still present in the browser log after reload.
                recovery_page.goto(base + '#/clientlog')
                expect(recovery_page.locator('#main-content')).to_contain_text('A previous page load required recovery')
                recovery_page.close()
            assert not forbidden, f'Network escaped static demo: {forbidden}'
            assert not errors, errors
            browser.close()
    finally:
        server.shutdown()
        server.server_close()
    print('Static showcase passed: missing-chunk auto-reload/repeat guard/manual retry/log retention, static Open Graph/preview image, demo Mastodon no-redirect/no-OAuth popup, welcome/Help tour startup, all Nana steps, Previous/Next/Finish/Exit and mobile tour, offer QR images/deep links and detail selection, loan applications/proposals/borrower consent, notebook commerce/refunds, Loans at 320/390/768/1024px, Nana reserves and book, public routes, browser health, notebook/font/mobile, economic indicators/help, lotto purchases/draws/payouts, voucher issue/print/redeem/replay, gift requests give/post/close, demographics/profiles, digital art buy/equip/mint/digest, good deeds claim/grant/add-25, bios, history paging; no API or external requests.')

if __name__ == '__main__':
    main()
