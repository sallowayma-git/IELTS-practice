(function initIndexInteractions(global) {
    'use strict';

    var settingsPrefetched = false;
    var settingsPrefetchPromise = null;
    var indexInteractionsInitialized = false;
    var licenseModalInitialized = false;
    var licenseModalInitializationPromise = null;
    var licenseModalRenderToken = 0;

    function ensureSettings() {
    if (settingsPrefetched) {
        return settingsPrefetchPromise || Promise.resolve();
        }
        settingsPrefetched = true;
        var loader = global.AppEntry && typeof global.AppEntry.ensureSettingsToolsGroup === 'function'
            ? global.AppEntry.ensureSettingsToolsGroup
            : function fallback() { return Promise.resolve(); };
        settingsPrefetchPromise = loader().catch(function swallow(error) {
            settingsPrefetched = false;
            settingsPrefetchPromise = null;
            console.warn('[IndexInteractions] 预加载 settings 失败:', error);
        });
        return settingsPrefetchPromise;
    }

    async function startListeningSprint() {
        var list = await global.resolveActiveLibraryIndex();
        var listeningExams = Array.isArray(list) ? list.filter(function (exam) { return exam && exam.type === 'listening'; }) : [];
        if (!listeningExams.length) {
            if (typeof global.showMessage === 'function') {
                global.showMessage('听力题库尚未加载', 'error');
            }
            return;
        }

        var selected = listeningExams[Math.floor(Math.random() * listeningExams.length)];
        if (typeof global.showMessage === 'function') {
            global.showMessage('听力随机冲刺: ' + selected.title, 'info');
        }

        if (typeof global.openExamWithFallback === 'function') {
            global.openExamWithFallback(selected);
        }
    }

    async function startInstantLaunch() {
        var list = await global.resolveActiveLibraryIndex();
        if (!Array.isArray(list) || !list.length) {
            if (typeof global.showMessage === 'function') {
                global.showMessage('题库尚未加载', 'error');
            }
            return;
        }

        var htmlPreferred = list.filter(function (exam) { return exam && exam.hasHtml; });
        var pool = htmlPreferred.length ? htmlPreferred : list;
        var selected = pool[Math.floor(Math.random() * pool.length)];

        if (typeof global.showMessage === 'function') {
            global.showMessage('即刻开局: ' + selected.title, 'info');
        }

        if (typeof global.openExamWithFallback === 'function') {
            global.openExamWithFallback(selected);
        }
    }

    function handleQuickLaneAction(target) {
        if (!target || !target.dataset) {
            return;
        }

        var action = target.dataset.laneAction;
        if (!action) {
            return;
        }

        switch (action) {
            case 'browse':
                (function () {
                    var laneCategory = target.dataset.laneCategory || 'all';
                    var laneType = target.dataset.laneType || 'all';

                    if (typeof global.browseCategory === 'function') {
                        global.browseCategory(laneCategory, laneType);
                        return;
                    }

                    if (global.app && typeof global.app.navigateToView === 'function') {
                        global.app.navigateToView('browse');
                    } else if (typeof global.showView === 'function') {
                        global.showView('browse', false);
                    }

                    if (typeof global.applyBrowseFilter === 'function') {
                        global.applyBrowseFilter(laneCategory, laneType);
                    } else if (laneType !== 'all' && typeof global.filterByType === 'function') {
                        setTimeout(function () { global.filterByType(laneType); }, 0);
                    }
                })();
                break;
            case 'listening-sprint':
                startListeningSprint();
                break;
            case 'instant-start':
                startInstantLaunch();
                break;
            case 'sync-library':
                if (typeof global.loadLibrary === 'function') {
                    global.loadLibrary();
                } else if (typeof global.showMessage === 'function') {
                    global.showMessage('题库加载模块未就绪', 'error');
                }
                break;
            case 'vocab-spark':
                if (typeof global.launchMiniGame === 'function') {
                    global.launchMiniGame('vocab-spark');
                }
                break;
            default:
                break;
        }
    }

    function setupQuickLaneInteractions() {
        document.addEventListener('click', function (event) {
            var laneButton = event.target.closest('[data-lane-action]');
            if (laneButton) {
                event.preventDefault();
                handleQuickLaneAction(laneButton);
                return;
            }

            var laneTrigger = event.target.closest('[data-action="launch-mini-game"]');
            if (laneTrigger) {
                event.preventDefault();
                if (typeof global.launchMiniGame === 'function') {
                    global.launchMiniGame(laneTrigger.dataset.game);
                }
            }
        });
    }

    function setupIndexSettingsButtons() {
        var bindings = [
            ['clear-cache-btn', function () { return typeof global.clearCache === 'function' && global.clearCache(); }],
            // The three library buttons now live inside the library manager
            // modal (#library-manager-modal). The entry button opens the modal;
            // #load-library-btn and #force-refresh-btn keep their ids so the
            // bindings below continue to resolve them after they moved. The
            // legacy #library-config-btn is removed entirely (its open-modal
            // job is now done by #library-manager-btn below).
            ['library-manager-btn', function () {
                if (global.LibraryManagerPanel && typeof global.LibraryManagerPanel.open === 'function') {
                    return global.LibraryManagerPanel.open();
                }
                if (typeof global.showLibraryConfigListV2 === 'function') {
                    return global.showLibraryConfigListV2();
                }
                return undefined;
            }],
            ['load-library-btn', function () {
                if (typeof global.showLibraryLoaderModal === 'function') {
                    global.showLibraryLoaderModal();
                } else if (typeof global.loadLibrary === 'function') {
                    global.loadLibrary(false);
                }
            }],
            ['force-refresh-btn', function () {
                var notify = function (type, msg) {
                    if (typeof global.showMessage === 'function') {
                        global.showMessage(msg, type);
                    }
                };

                notify('info', '正在强制刷新题库...');

                if (typeof global.loadLibrary === 'function') {
                    try {
                        global.__forceLibraryRefreshInProgress = true;
                        var result = global.loadLibrary(true);
                        if (result && typeof result.then === 'function') {
                            result.then(function () {
                                if (global.__forceLibraryRefreshInProgress) {
                                    notify('success', '题库刷新完成');
                                    global.__forceLibraryRefreshInProgress = false;
                                }
                            }).catch(function (error) {
                                notify('error', '题库刷新失败: ' + (error && error.message || error));
                                global.__forceLibraryRefreshInProgress = false;
                            });
                        } else {
                            setTimeout(function () {
                                if (global.__forceLibraryRefreshInProgress) {
                                    notify('success', '题库刷新完成');
                                    global.__forceLibraryRefreshInProgress = false;
                                }
                            }, 800);
                        }
                    } catch (error) {
                        notify('error', '题库刷新失败: ' + (error && error.message || error));
                        global.__forceLibraryRefreshInProgress = false;
                    }
                }
            }],
            ['theme-switcher-btn-entry', function () { return typeof global.showThemeSwitcherModal === 'function' && global.showThemeSwitcherModal(); }],
            ['show-onboarding-btn', function () {
                return global.OnboardingTour && typeof global.OnboardingTour.start === 'function'
                    ? global.OnboardingTour.start(true)
                    : undefined;
            }],
            ['external-backup-entry-btn', function () {
                return ensureSettings().then(function () {
                    return global.ExternalBackupService && typeof global.ExternalBackupService.openModal === 'function'
                        ? global.ExternalBackupService.openModal()
                        : undefined;
                });
            }],
            ['create-backup-btn', function () {
                return ensureSettings().then(function () {
                    return typeof global.createManualBackup === 'function' && global.createManualBackup();
                });
            }],
            ['backup-list-btn', function () {
                return ensureSettings().then(function () {
                    return typeof global.showBackupList === 'function' && global.showBackupList();
                });
            }],
            ['export-data-btn', function () {
                return ensureSettings().then(function () {
                    return typeof global.exportAllData === 'function' && global.exportAllData();
                });
            }],
            ['import-data-btn', function () {
                return ensureSettings().then(function () {
                    return typeof global.importData === 'function' && global.importData();
                });
            }]
        ];

        bindings.forEach(function (pair) {
            var id = pair[0];
            var handler = pair[1];
            var button = document.getElementById(id);
            if (button && typeof handler === 'function') {
                button.addEventListener('click', function (event) {
                    event.preventDefault();
                    handler();
                });
            }
        });
    }

    function refreshPracticeSummaryDependentLayout() {
        global.setTimeout(function () {
            try {
                global.dispatchEvent(new Event('resize'));
            } catch (_) { }
        }, 680);
    }

    function togglePracticeSummary(target) {
        var practiceView = global.document ? global.document.getElementById('practice-view') : null;
        var region = global.document ? global.document.getElementById('practice-summary-region') : null;
        var button = target || (global.document ? global.document.getElementById('practice-summary-toggle') : null);
        if (!practiceView || !region || !button) {
            return;
        }

        var collapsed = !practiceView.classList.contains('is-practice-summary-collapsed');
        practiceView.classList.toggle('is-practice-summary-collapsed', collapsed);
        button.setAttribute('aria-expanded', collapsed ? 'false' : 'true');
        button.setAttribute('aria-label', collapsed ? '展开练习统计卡片' : '折叠练习统计卡片');
        region.setAttribute('aria-hidden', collapsed ? 'true' : 'false');
        region.inert = collapsed;
        if (collapsed && region.contains(global.document.activeElement)) {
            button.focus();
        }
        if (global.AppData && global.AppData.preferences
            && typeof global.AppData.preferences.patchPracticeDashboard === 'function') {
            global.AppData.preferences.patchPracticeDashboard({ summaryCollapsed: collapsed }).catch(function (error) {
                console.warn('[PracticeDashboard] 折叠偏好保存失败:', error);
            });
        }
        refreshPracticeSummaryDependentLayout();
    }

    function handleInlineAction(action, target) {
        var value = target && target.dataset ? target.dataset.actionValue : undefined;

        switch (action) {
            case 'filter-exams':
                return typeof global.filterByType === 'function' ? global.filterByType(value || 'all') : undefined;
            case 'filter-frequency':
                return typeof global.filterByFrequency === 'function' ? global.filterByFrequency(value || 'all') : undefined;
            case 'filter-records':
                return typeof global.filterRecordsByType === 'function' ? global.filterRecordsByType(value || 'all') : undefined;
            case 'clear-search':
                return typeof global.clearSearch === 'function' ? global.clearSearch() : undefined;
            case 'export-practice-markdown':
                return global.AppActions && typeof global.AppActions.exportPracticeMarkdown === 'function'
                    ? global.AppActions.exportPracticeMarkdown()
                    : undefined;
            case 'toggle-bulk-delete':
                return typeof global.toggleBulkDelete === 'function' ? global.toggleBulkDelete() : undefined;
            case 'toggle-practice-review-mode':
                return typeof global.togglePracticeReviewMode === 'function' ? global.togglePracticeReviewMode() : undefined;
            case 'clear-practice-data':
                return typeof global.clearPracticeData === 'function' ? global.clearPracticeData() : undefined;
            case 'toggle-practice-summary':
                return togglePracticeSummary(target);
            case 'show-achievements':
                return typeof global.showAchievements === 'function' ? global.showAchievements() : undefined;
            case 'hide-achievements':
                return typeof global.hideAchievements === 'function' ? global.hideAchievements() : undefined;
            case 'hide-theme-switcher':
                return typeof global.hideThemeSwitcherModal === 'function' ? global.hideThemeSwitcherModal() : undefined;
            case 'switch-bg-theme':
                return typeof global.switchBgTheme === 'function' ? global.switchBgTheme(value) : undefined;
            case 'accept-license':
                return typeof global.acceptGplLicense === 'function' ? global.acceptGplLicense() : undefined;
            default:
                return undefined;
        }
    }

    function setupDeclarativeActions() {
        if (global.__indexDeclarativeActionsInitialized) {
            return;
        }

        function isExamSearchTarget(target) {
            return !!(target && target.dataset && target.dataset.indexAction === 'search-exams');
        }

        document.addEventListener('click', function (event) {
            var target = event.target && event.target.closest
                ? event.target.closest('[data-index-action]')
                : null;
            if (!target) {
                return;
            }
            event.preventDefault();
            handleInlineAction(target.dataset.indexAction, target);
        });

        document.addEventListener('input', function (event) {
            var target = event.target;
            if (!isExamSearchTarget(target)) {
                return;
            }
            if (typeof global.searchExams === 'function') {
                global.searchExams(target.value);
            }
        });

        document.addEventListener('keydown', function (event) {
            var target = event.target;
            if (!isExamSearchTarget(target) || event.isComposing || event.keyCode === 229 || event.key !== 'Enter') {
                return;
            }
            if (typeof event.preventDefault === 'function') {
                event.preventDefault();
            }
            if (typeof global.searchExams === 'function') {
                global.searchExams(target.value);
            }
        });

        global.__indexDeclarativeActionsInitialized = true;
    }

    function getLicenseModal() {
        return global.document ? global.document.getElementById('license-modal') : null;
    }

    function getConsentPreferences() {
        var preferences = global.AppData && global.AppData.preferences;
        if (!preferences || typeof preferences.getConsent !== 'function' || typeof preferences.setConsent !== 'function') {
            throw new Error('AppData preferences consent API is unavailable');
        }
        return preferences;
    }

    function hasAcceptedLicense() {
        return Promise.resolve().then(function () {
            return getConsentPreferences().getConsent();
        }).then(function (consent) {
            return !!(consent && consent.hasSeenGplLicense === true);
        });
    }

    function showLicenseModal() {
        var modal = getLicenseModal();
        if (!modal) {
            return;
        }
        var renderToken = ++licenseModalRenderToken;
        global.requestAnimationFrame(function () {
            global.requestAnimationFrame(function () {
                if (renderToken !== licenseModalRenderToken) {
                    return;
                }
                modal.classList.add('show');
            });
        });
    }

    function hideLicenseModal() {
        licenseModalRenderToken += 1;
        var modal = getLicenseModal();
        if (modal) {
            modal.classList.remove('show');
        }
    }

    function acceptGplLicense() {
        var preferences;
        return Promise.resolve().then(function () {
            preferences = getConsentPreferences();
            return preferences.getConsent();
        }).then(function (consent) {
            return preferences.setConsent(Object.assign({}, consent || {}, {
                hasSeenGplLicense: true
            }));
        }).then(function () {
            hideLicenseModal();
            return true;
        }).catch(function (error) {
            console.error('[LicenseModal] Failed to save GPL license consent:', error);
            return false;
        });
    }

    function initLicenseModal() {
        if (licenseModalInitialized) {
            return licenseModalInitializationPromise || Promise.resolve();
        }
        licenseModalInitialized = true;
        licenseModalInitializationPromise = hasAcceptedLicense().then(function (accepted) {
            if (!accepted) {
                showLicenseModal();
            }
        }).catch(function (error) {
            console.error('[LicenseModal] Failed to load GPL license consent:', error);
            showLicenseModal();
        });
        return licenseModalInitializationPromise;
    }

    global.LicenseModal = Object.assign({}, global.LicenseModal || {}, {
        init: initLicenseModal,
        show: showLicenseModal,
        hide: hideLicenseModal,
        accept: acceptGplLicense,
        hasAccepted: hasAcceptedLicense
    });
    global.acceptGplLicense = acceptGplLicense;

    function initializeIndexInteractions() {
        setupIndexSettingsButtons();
        setupQuickLaneInteractions();
        setupDeclarativeActions();
    }

    function init() {
        if (indexInteractionsInitialized) {
            return;
        }
        indexInteractionsInitialized = true;
        initializeIndexInteractions();
        initLicenseModal();
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', init);
    } else {
        init();
    }

    global.ensureIndexInteractions = function ensureIndexInteractions() {
        init();
    };
})(typeof window !== 'undefined' ? window : this);
